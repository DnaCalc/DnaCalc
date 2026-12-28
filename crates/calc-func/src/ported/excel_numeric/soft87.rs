//! The x87 in software (dc-8dg): the 80-bit extended format and the x87 operations Excel's CRT
//! sequences reach, in portable Rust, so the chains in [`super`] give the same bits on wasm32 as
//! the hardware gives on x86_64.
//!
//! # What is emulated
//! The extended format (64-bit significand with its explicit integer bit, 15-bit exponent) and,
//! under any control word (precision 24/53/64, the four rounding modes):
//! * `FADD`/`FSUB`/`FMUL`/`FDIV`/`FSQRT`/`FRNDINT`/`FSCALE`/`FPREM1`, exactly as IEEE 754 defines
//!   them (one rounding of the exact result to the precision field);
//! * the binary64 store (`FSTP qword`), including the subnormal range and overflow;
//! * the ROM constants `FLDPI`, `FLDL2E`, `FLDL2T`, `FLDLN2`, `FLDLG2` and `FLD1`;
//! * the transcendental instructions `F2XM1`, `FYL2X`, `FPATAN`, `FPTAN`, `FSIN` and `FCOS`, as
//!   the exact function of their extended operands rounded once to the precision field. The
//!   value is formed in a 128-bit software float (series after argument reduction) whose error
//!   is far below the 64-bit rounding step;
//! * the same instructions as an Intel and as an AMD processor answer them (`intel`, `amd`),
//!   with each maker's reduction, tables, polynomials and roundings in between.
//!
//! The hardware transcendental instructions are microcode, not specified to round correctly; the
//! module tests measure where the exact-then-rounded form and the hardware differ, operation by
//! operation and chain by chain (see `tests`).
//!
//! # Range
//! Results stay inside the normal extended exponent range in every chain Excel runs. The Intel
//! transcendental value models also handle extended subnormal results. Other operations flush
//! extended results below `2^-16382` to zero.
//! `FPREM1` reduces in one exact step whatever the exponent difference (the hardware reports the
//! quotient bits of its last partial step, which can differ when the difference is 64 or more).

#![allow(clippy::many_single_char_names)]

/// An x87 80-bit extended value as its memory image (`fstp tbyte`): bytes 0..8 hold the 64-bit
/// significand with its explicit integer bit, bytes 8..10 the sign bit and the 15-bit exponent
/// (bias 16383). The same image moves through the hardware (`fld tbyte`/`fstp tbyte`) unchanged.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Ext80(pub [u8; 10]);

impl core::fmt::Debug for Ext80 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut hex = String::with_capacity(20);
        for b in self.0.iter().rev() {
            hex.push_str(&format!("{b:02x}"));
        }
        write!(f, "Ext80(0x{hex})")
    }
}

/// PC=64, round-to-nearest-even, all exceptions masked (Excel's control word, as measured).
pub(crate) const CW_PC64_RN: u16 = 0x133F;
/// PC=53 (double), round-to-nearest-even, all exceptions masked.
pub(crate) const CW_PC53_RN: u16 = 0x123F;
/// PC=24 (single), round-to-nearest-even, all exceptions masked.
pub(crate) const CW_PC24_RN: u16 = 0x103F;

/// The rounding-control field of a control word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Rc {
    Nearest,
    Down,
    Up,
    Zero,
}

fn rc_of(cw: u16) -> Rc {
    match (cw >> 10) & 3 {
        0 => Rc::Nearest,
        1 => Rc::Down,
        2 => Rc::Up,
        _ => Rc::Zero,
    }
}

/// The significand width the precision-control field selects.
fn precision_of(cw: u16) -> u32 {
    match (cw >> 8) & 3 {
        0 => 24,
        2 => 53,
        _ => 64,
    }
}

// ---------------------------------------------------------------------------------------------
// The format.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Zero,
    Finite,
    Inf,
    Nan,
}

/// An unpacked extended value: `sig * 2^(exp - 63)` with the top bit of `sig` set when finite.
#[derive(Clone, Copy, Debug)]
struct Unpacked {
    neg: bool,
    class: Class,
    exp: i32,
    sig: u64,
}

const BIAS: i32 = 16383;

fn unpack(x: &Ext80) -> Unpacked {
    let b = &x.0;
    let sig = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
    let se = u16::from_le_bytes([b[8], b[9]]);
    let neg = se & 0x8000 != 0;
    let biased = (se & 0x7fff) as i32;
    if biased == 0x7fff {
        let class = if sig << 1 == 0 {
            Class::Inf
        } else {
            Class::Nan
        };
        return Unpacked {
            neg,
            class,
            exp: 0,
            sig,
        };
    }
    if sig == 0 {
        return Unpacked {
            neg,
            class: Class::Zero,
            exp: 0,
            sig: 0,
        };
    }
    // An extended subnormal (biased 0) has the exponent of biased 1; an unnormal is read by its
    // value as well.
    let exp0 = if biased == 0 { 1 - BIAS } else { biased - BIAS };
    let lz = sig.leading_zeros() as i32;
    Unpacked {
        neg,
        class: Class::Finite,
        exp: exp0 - lz,
        sig: sig << lz,
    }
}

/// A positive extended value from its biased exponent and its significand, for constant tables.
pub(crate) const fn ext_const(biased: u16, sig: u64) -> Ext80 {
    let s = sig.to_le_bytes();
    let e = biased.to_le_bytes();
    Ext80([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], e[0], e[1]])
}

fn pack_raw(neg: bool, biased: u16, sig: u64) -> Ext80 {
    let mut out = [0u8; 10];
    out[..8].copy_from_slice(&sig.to_le_bytes());
    let se = biased | if neg { 0x8000 } else { 0 };
    out[8..].copy_from_slice(&se.to_le_bytes());
    Ext80(out)
}

fn zero(neg: bool) -> Ext80 {
    pack_raw(neg, 0, 0)
}

fn inf(neg: bool) -> Ext80 {
    pack_raw(neg, 0x7fff, 0x8000_0000_0000_0000)
}

/// The x87 "real indefinite" quiet NaN, the result of an invalid operation.
fn indefinite() -> Ext80 {
    pack_raw(true, 0x7fff, 0xC000_0000_0000_0000)
}

/// Packs a finite value `sig * 2^(exp - 63)` (top bit of `sig` set), already rounded.
fn pack(neg: bool, exp: i32, sig: u64) -> Ext80 {
    let biased = exp + BIAS;
    if biased >= 0x7fff {
        return inf(neg);
    }
    if biased <= 0 {
        // Below the normal extended range: no chain reaches it (see the module docs).
        return zero(neg);
    }
    pack_raw(neg, biased as u16, sig)
}

/// Where the discarded part of a value lies relative to half a unit of the kept part.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rest {
    Zero,
    Below,
    Half,
    Above,
}

/// `v >> shift` rounded to an integer under `rc`, with `sticky` saying whether nonzero bits lie
/// below `v`. `shift` may exceed 127 (everything is discarded).
fn round_shift(v: u128, shift: u32, sticky: bool, neg: bool, rc: Rc) -> u128 {
    let (keep, rest) = if shift == 0 {
        (v, if sticky { Rest::Below } else { Rest::Zero })
    } else if shift <= 128 {
        let keep = if shift == 128 { 0 } else { v >> shift };
        let low = if shift == 128 {
            v
        } else {
            v & ((1u128 << shift) - 1)
        };
        let half = 1u128 << (shift - 1);
        let rest = if low == 0 && !sticky {
            Rest::Zero
        } else if low < half {
            Rest::Below
        } else if low == half {
            if sticky { Rest::Above } else { Rest::Half }
        } else {
            Rest::Above
        };
        (keep, rest)
    } else {
        (
            0,
            if v == 0 && !sticky {
                Rest::Zero
            } else {
                Rest::Below
            },
        )
    };
    let up = match rc {
        Rc::Nearest => rest == Rest::Above || (rest == Rest::Half && keep & 1 == 1),
        Rc::Zero => false,
        Rc::Up => rest != Rest::Zero && !neg,
        Rc::Down => rest != Rest::Zero && neg,
    };
    keep + up as u128
}

/// Rounds `m * 2^(e - 127)` (top bit of `m` set, `sticky` for nonzero bits below `m`) to `p`
/// significant bits and packs it.
fn round_pack(neg: bool, e: i32, m: u128, sticky: bool, p: u32, rc: Rc) -> Ext80 {
    debug_assert!(m >> 127 == 1);
    let mut keep = round_shift(m, 128 - p, sticky, neg, rc);
    let mut e = e;
    if keep >> p != 0 {
        keep >>= 1;
        e += 1;
    }
    pack(neg, e, (keep << (64 - p)) as u64)
}

/// Normalizes a nonzero `m * 2^(e - 127)` so the top bit of `m` is set, then rounds and packs.
fn normalize_round_pack(neg: bool, e: i32, m: u128, sticky: bool, p: u32, rc: Rc) -> Ext80 {
    let lz = m.leading_zeros();
    round_pack(neg, e - lz as i32, m << lz, sticky, p, rc)
}

// ---------------------------------------------------------------------------------------------
// Loads, stores and constants.
// ---------------------------------------------------------------------------------------------

/// `FLD qword`: exact (every binary64 is an extended value).
pub(crate) fn ext_from_f64(x: f64) -> Ext80 {
    let bits = x.to_bits();
    let neg = bits >> 63 != 0;
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & 0x000f_ffff_ffff_ffff;
    if biased == 0x7ff {
        if frac == 0 {
            return inf(neg);
        }
        // A quiet NaN keeps its payload in the top of the significand.
        return pack_raw(neg, 0x7fff, 0xC000_0000_0000_0000 | (frac << 11));
    }
    if biased == 0 {
        if frac == 0 {
            return zero(neg);
        }
        let lz = frac.leading_zeros() as i32; // >= 12
        // value = frac * 2^-1074; leading bit at 63 - lz.
        let exp = (63 - lz) - 1074;
        return pack(neg, exp, frac << lz);
    }
    pack(neg, biased - 1023, (frac | (1u64 << 52)) << 11)
}

/// `FSTP qword`: the binary64 store, rounded under the control word's rounding field (the
/// precision field does not apply to stores). Overflow and the subnormal range follow the
/// masked-exception results.
pub(crate) fn ext_to_f64(x: &Ext80, cw: u16) -> f64 {
    let u = unpack(x);
    let sign = if u.neg { 1u64 << 63 } else { 0 };
    match u.class {
        Class::Zero => return f64::from_bits(sign),
        Class::Inf => return f64::from_bits(sign | 0x7ff0_0000_0000_0000),
        Class::Nan => return f64::from_bits(sign | 0x7ff8_0000_0000_0000 | ((u.sig << 1) >> 12)),
        Class::Finite => {}
    }
    let rc = rc_of(cw);
    let overflow = || {
        let to_inf = match rc {
            Rc::Nearest => true,
            Rc::Zero => false,
            Rc::Up => !u.neg,
            Rc::Down => u.neg,
        };
        if to_inf {
            f64::from_bits(sign | 0x7ff0_0000_0000_0000)
        } else {
            f64::from_bits(sign | 0x7fef_ffff_ffff_ffff)
        }
    };
    if u.exp > 1023 {
        return overflow();
    }
    if u.exp >= -1022 {
        let mut keep = round_shift(u.sig as u128, 11, false, u.neg, rc) as u64;
        let mut e = u.exp;
        if keep >> 53 != 0 {
            keep >>= 1;
            e += 1;
        }
        if e > 1023 {
            return overflow();
        }
        return f64::from_bits(sign | (((e + 1023) as u64) << 52) | (keep & 0x000f_ffff_ffff_ffff));
    }
    // Subnormal range: units of 2^-1074. value / 2^-1074 = sig * 2^(exp + 1011).
    let shift = (-(u.exp + 1011)) as u32; // >= 12
    let keep = round_shift(u.sig as u128, shift, false, u.neg, rc) as u64;
    f64::from_bits(sign | keep)
}

/// `FLDPI`: pi rounded to the 64-bit significand.
pub(crate) fn ext_pi() -> Ext80 {
    pack(false, 1, 0xC90F_DAA2_2168_C235)
}

/// `FLDL2E`: log2(e).
pub(crate) fn ext_l2e() -> Ext80 {
    pack(false, 0, 0xB8AA_3B29_5C17_F0BC)
}

/// `FLDL2T`: log2(10).
pub(crate) fn ext_l2t() -> Ext80 {
    pack(false, 1, 0xD49A_784B_CD1B_8AFE)
}

/// `FLDLN2`: ln 2.
pub(crate) fn ext_ln2() -> Ext80 {
    pack(false, -1, 0xB172_17F7_D1CF_79AC)
}

/// `FLDLG2`: log10(2).
pub(crate) fn ext_lg2() -> Ext80 {
    pack(false, -2, 0x9A20_9A84_FBCF_F799)
}

/// `FLD1`.
pub(crate) fn ext_one() -> Ext80 {
    pack(false, 0, 0x8000_0000_0000_0000)
}

// ---------------------------------------------------------------------------------------------
// The exact operations.
// ---------------------------------------------------------------------------------------------

/// `FABS`.
pub(crate) fn ext_abs(x: &Ext80, _cw: u16) -> Ext80 {
    let mut out = *x;
    out.0[9] &= 0x7f;
    out
}

/// `FCHS`.
pub(crate) fn ext_chs(x: &Ext80, _cw: u16) -> Ext80 {
    let mut out = *x;
    out.0[9] ^= 0x80;
    out
}

/// Rounds a finite extended value to the precision field (what an operation with an exact
/// result still does under PC=53 or PC=24).
fn round_finite(u: &Unpacked, cw: u16) -> Ext80 {
    round_pack(
        u.neg,
        u.exp,
        (u.sig as u128) << 64,
        false,
        precision_of(cw),
        rc_of(cw),
    )
}

/// `FADD`: `a + b`, rounded once.
pub(crate) fn ext_add(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 {
    add_unpacked(unpack(a), unpack(b), cw)
}

/// `FSUB`: `a - b`, rounded once.
pub(crate) fn ext_sub(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 {
    let mut b = unpack(b);
    b.neg = !b.neg;
    add_unpacked(unpack(a), b, cw)
}

fn add_unpacked(a: Unpacked, b: Unpacked, cw: u16) -> Ext80 {
    let rc = rc_of(cw);
    match (a.class, b.class) {
        (Class::Nan, _) | (_, Class::Nan) => return indefinite(),
        (Class::Inf, Class::Inf) => {
            return if a.neg == b.neg {
                inf(a.neg)
            } else {
                indefinite()
            };
        }
        (Class::Inf, _) => return inf(a.neg),
        (_, Class::Inf) => return inf(b.neg),
        (Class::Zero, Class::Zero) => {
            let neg = if a.neg == b.neg {
                a.neg
            } else {
                rc == Rc::Down
            };
            return zero(neg);
        }
        (Class::Zero, _) => return round_finite(&b, cw),
        (_, Class::Zero) => return round_finite(&a, cw),
        _ => {}
    }
    // |big| >= |small|.
    let (big, small) = if (a.exp, a.sig) >= (b.exp, b.sig) {
        (a, b)
    } else {
        (b, a)
    };
    let d = (big.exp - small.exp) as u32;
    let mb = (big.sig as u128) << 62;
    let ms0 = (small.sig as u128) << 62;
    let ms = if d == 0 {
        ms0
    } else if d >= 126 {
        1 // every bit is below the kept range: jam
    } else {
        let lost = ms0 & ((1u128 << d) - 1) != 0;
        (ms0 >> d) | lost as u128
    };
    let s = if big.neg == small.neg {
        mb + ms
    } else {
        mb - ms
    };
    if s == 0 {
        return zero(rc == Rc::Down);
    }
    // value = s * 2^(big.exp - 125)
    normalize_round_pack(big.neg, big.exp + 2, s, false, precision_of(cw), rc)
}

/// `FMUL`: `a * b`, rounded once.
pub(crate) fn ext_mul(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 {
    let (a, b) = (unpack(a), unpack(b));
    let neg = a.neg != b.neg;
    match (a.class, b.class) {
        (Class::Nan, _) | (_, Class::Nan) => return indefinite(),
        (Class::Inf, Class::Zero) | (Class::Zero, Class::Inf) => return indefinite(),
        (Class::Inf, _) | (_, Class::Inf) => return inf(neg),
        (Class::Zero, _) | (_, Class::Zero) => return zero(neg),
        _ => {}
    }
    let p = (a.sig as u128) * (b.sig as u128); // in [2^126, 2^128)
    // value = p * 2^(a.exp + b.exp - 126)
    normalize_round_pack(
        neg,
        a.exp + b.exp + 1,
        p,
        false,
        precision_of(cw),
        rc_of(cw),
    )
}

/// `FDIV`: `a / b`, rounded once.
pub(crate) fn ext_div(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 {
    let (a, b) = (unpack(a), unpack(b));
    let neg = a.neg != b.neg;
    match (a.class, b.class) {
        (Class::Nan, _) | (_, Class::Nan) => return indefinite(),
        (Class::Inf, Class::Inf) | (Class::Zero, Class::Zero) => return indefinite(),
        (Class::Inf, _) | (_, Class::Zero) => return inf(neg),
        (Class::Zero, _) | (_, Class::Inf) => return zero(neg),
        _ => {}
    }
    let num = (a.sig as u128) << 64;
    let den = b.sig as u128;
    let mut q = num / den;
    let mut r = num % den;
    let mut e = a.exp - b.exp; // leading-bit exponent when q has 65 bits
    if q >> 64 == 0 {
        // q has 64 bits: take one more quotient bit so a guard bit exists.
        r <<= 1;
        q <<= 1;
        if r >= den {
            r -= den;
            q |= 1;
        }
        e -= 1;
    }
    // q has 65 bits (top bit 64); place it at bit 127.
    round_pack(neg, e, q << 63, r != 0, precision_of(cw), rc_of(cw))
}

/// `floor(sqrt(n))` for a 128-bit `n`.
fn isqrt(n: u128) -> u128 {
    if n == 0 {
        return 0;
    }
    let mut x = (n as f64).sqrt() as u128;
    // Two Newton steps from a 50-bit estimate, then settle exactly.
    for _ in 0..2 {
        if x == 0 {
            x = 1;
        }
        x = (x + n / x) / 2;
    }
    while x.checked_mul(x).is_none_or(|sq| sq > n) {
        x -= 1;
    }
    while (x + 1).checked_mul(x + 1).is_some_and(|sq| sq <= n) {
        x += 1;
    }
    x
}

/// `FSQRT`: correctly rounded square root.
pub(crate) fn ext_sqrt(x: &Ext80, cw: u16) -> Ext80 {
    let u = unpack(x);
    match u.class {
        Class::Nan => return indefinite(),
        Class::Zero => return *x,
        Class::Inf => return if u.neg { indefinite() } else { *x },
        Class::Finite => {}
    }
    if u.neg {
        return indefinite();
    }
    // value = sig * 2^(exp - 63); scale so the exponent left over is even.
    let s = if u.exp.rem_euclid(2) == 0 { 63 } else { 64 };
    let n = (u.sig as u128) << s;
    let root = isqrt(n); // 64 bits
    let rem = n - root * root;
    // sqrt = (root + delta) * 2^((exp - 63 - s) / 2), delta in [0, 1); delta >= 1/2 iff rem > root.
    let guard: u128 = if rem == 0 {
        0
    } else if rem > root {
        3 << 62
    } else {
        1 << 62
    };
    let m = (root << 64) | guard;
    let e = (u.exp - 63 - s as i32) / 2 + 63;
    round_pack(false, e, m, false, precision_of(cw), rc_of(cw))
}

/// `FRNDINT`: round to an integer under the rounding field.
pub(crate) fn ext_rndint(x: &Ext80, cw: u16) -> Ext80 {
    let u = unpack(x);
    if u.class != Class::Finite || u.exp >= 63 {
        return *x;
    }
    let shift = (63 - u.exp) as u32;
    let k = round_shift(u.sig as u128, shift, false, u.neg, rc_of(cw));
    if k == 0 {
        return zero(u.neg);
    }
    let lz = k.leading_zeros() as i32; // k <= 2^63
    pack(u.neg, 127 - lz, (k << (lz - 64)) as u64)
}

/// `FSCALE`: `x * 2^trunc(k)`.
pub(crate) fn ext_scale(x: &Ext80, k: &Ext80, cw: u16) -> Ext80 {
    let (u, ku) = (unpack(x), unpack(k));
    if u.class != Class::Finite {
        return *x;
    }
    match ku.class {
        Class::Nan => return indefinite(),
        Class::Inf => return if ku.neg { zero(u.neg) } else { inf(u.neg) },
        Class::Zero => return *x,
        Class::Finite => {}
    }
    let n: i64 = if ku.exp < 0 {
        0
    } else if ku.exp >= 31 {
        if ku.neg { -(1 << 31) } else { 1 << 31 }
    } else {
        let mag = (ku.sig >> (63 - ku.exp)) as i64;
        if ku.neg { -mag } else { mag }
    };
    let e = u.exp as i64 + n;
    if e > i32::MAX as i64 / 2 {
        return inf(u.neg);
    }
    if e < i32::MIN as i64 / 2 {
        return zero(u.neg);
    }
    let _ = cw;
    pack(u.neg, e as i32, u.sig)
}

/// `FPREM1`, run to completion: the IEEE remainder `x - Q*m` (`Q` the integer nearest `x/m`,
/// ties to even), exact, with the low three bits of `|Q|`
/// (bit 0 = Q0, bit 1 = Q1, bit 2 = Q2).
pub(crate) fn ext_prem1_quo(x: &Ext80, modulus: &Ext80, _cw: u16) -> (Ext80, u8) {
    let (a, m) = (unpack(x), unpack(modulus));
    match (a.class, m.class) {
        (Class::Finite, Class::Finite) => {}
        (Class::Zero, Class::Finite) | (Class::Zero, Class::Inf) => return (*x, 0),
        (Class::Finite, Class::Inf) => return (*x, 0),
        _ => return (indefinite(), 0),
    }
    let (am, mm) = (a.sig as u128, m.sig as u128);
    let d = a.exp - m.exp;
    // |x| = Q*|m| + rem, with rem in units of 2^(m.exp - 63) as a signed 129-bit amount.
    let (q, rem_mag, rem_neg) = if d < -1 {
        (0u128, None, false)
    } else if d == -1 {
        // |x|/|m| in [1/4, 1): Q = 1 iff |x| > |m|/2, i.e. a.sig > m.sig (equality is a tie to 0).
        if am > mm {
            // |x| - |m| = (a.sig - 2 m.sig) * 2^(a.exp - 63): negative.
            (1, Some(((2 * mm - am), a.exp)), true)
        } else {
            (0, None, false)
        }
    } else {
        // |x| = am * 2^(m.exp - 63 + d); reduce am * 2^d modulo mm exactly.
        let d = d as u32;
        let (mut q, mut r) = if d <= 63 {
            let n = am << d;
            (n / mm, n % mm)
        } else {
            // Long reduction: the quotient's low bits are those of the whole quotient.
            let mut r = am % mm;
            let mut q_low: u128 = am / mm;
            for _ in 0..d {
                q_low = (q_low << 1) & 0xff;
                r <<= 1;
                if r >= mm {
                    r -= mm;
                    q_low |= 1;
                }
            }
            (q_low, r)
        };
        let twice = 2 * r;
        let up = twice > mm || (twice == mm && q & 1 == 1);
        if up {
            q += 1;
            r = mm - r;
            (q, Some((r, m.exp)), true)
        } else {
            (q, Some((r, m.exp)), false)
        }
    };
    let quo = (q & 7) as u8;
    let rem = match rem_mag {
        None => *x,
        Some((0, _)) => zero(a.neg),
        Some((mag, exp)) => {
            let neg = a.neg != rem_neg;
            // value = mag * 2^(exp - 63)
            normalize_round_pack(neg, exp + 64, mag, false, 64, Rc::Nearest)
        }
    };
    (rem, quo)
}

// ---------------------------------------------------------------------------------------------
// The 128-bit software float the transcendental instructions are formed in.
// ---------------------------------------------------------------------------------------------

/// `m * 2^(e - 127)`, `m`'s top bit set (or `m == 0` for zero). Operations truncate; each keeps
/// about 126 correct bits.
#[derive(Clone, Copy, Debug)]
struct Big {
    neg: bool,
    e: i32,
    m: u128,
}

const BIG_ZERO: Big = Big {
    neg: false,
    e: 0,
    m: 0,
};
/// ln 2 to 128 bits.
const LN2_M: u128 = 0xB172_17F7_D1CF_79AB_C9E3_B398_03F2_F6AF;
/// pi to 128 bits.
const PI_M: u128 = 0xC90F_DAA2_2168_C234_C4C6_628B_80DC_1CD1;
/// sqrt(2) to 128 bits.
const SQRT2_M: u128 = 0xB504_F333_F9DE_6484_597D_89B3_754A_BE9F;

impl Big {
    fn norm(neg: bool, e: i32, m: u128) -> Big {
        if m == 0 {
            return BIG_ZERO;
        }
        let lz = m.leading_zeros();
        Big {
            neg,
            e: e - lz as i32,
            m: m << lz,
        }
    }

    fn from_unpacked(u: &Unpacked) -> Big {
        if u.class == Class::Zero {
            return BIG_ZERO;
        }
        Big {
            neg: u.neg,
            e: u.exp,
            m: (u.sig as u128) << 64,
        }
    }

    fn from_u64(n: u64) -> Big {
        Big::norm(false, 127, n as u128)
    }

    fn ln2() -> Big {
        Big {
            neg: false,
            e: -1,
            m: LN2_M,
        }
    }

    fn pi() -> Big {
        Big {
            neg: false,
            e: 1,
            m: PI_M,
        }
    }

    fn is_zero(&self) -> bool {
        self.m == 0
    }

    fn neg(self) -> Big {
        Big {
            neg: !self.neg,
            ..self
        }
    }

    fn scale2(self, k: i32) -> Big {
        if self.is_zero() {
            self
        } else {
            Big {
                e: self.e + k,
                ..self
            }
        }
    }

    fn add(self, b: Big) -> Big {
        if self.is_zero() {
            return b;
        }
        if b.is_zero() {
            return self;
        }
        let (big, small) = if (self.e, self.m) >= (b.e, b.m) {
            (self, b)
        } else {
            (b, self)
        };
        let d = (big.e - small.e) as u32;
        let sm = if d >= 128 { 0 } else { small.m >> d };
        if big.neg == small.neg {
            let (s, carry) = big.m.overflowing_add(sm);
            if carry {
                Big {
                    neg: big.neg,
                    e: big.e + 1,
                    m: (s >> 1) | (1u128 << 127),
                }
            } else {
                Big {
                    neg: big.neg,
                    e: big.e,
                    m: s,
                }
            }
        } else {
            Big::norm(big.neg, big.e, big.m - sm)
        }
    }

    fn sub(self, b: Big) -> Big {
        self.add(b.neg())
    }

    fn mul(self, b: Big) -> Big {
        if self.is_zero() || b.is_zero() {
            return BIG_ZERO;
        }
        let (a1, a0) = (self.m >> 64, self.m & 0xffff_ffff_ffff_ffff);
        let (b1, b0) = (b.m >> 64, b.m & 0xffff_ffff_ffff_ffff);
        let ll = a0 * b0;
        let lh = a0 * b1;
        let hl = a1 * b0;
        let hh = a1 * b1;
        let mid = (ll >> 64) + (lh & 0xffff_ffff_ffff_ffff) + (hl & 0xffff_ffff_ffff_ffff);
        let hi = hh + (lh >> 64) + (hl >> 64) + (mid >> 64);
        let lo_top = (mid & 0xffff_ffff_ffff_ffff) >> 63; // next bit below hi
        let neg = self.neg != b.neg;
        // product = hi * 2^128 + ..., value = product * 2^(ea + eb - 254)
        if hi >> 127 == 1 {
            Big {
                neg,
                e: self.e + b.e + 1,
                m: hi,
            }
        } else {
            Big {
                neg,
                e: self.e + b.e,
                m: (hi << 1) | lo_top,
            }
        }
    }

    fn div(self, b: Big) -> Big {
        debug_assert!(!b.is_zero());
        if self.is_zero() {
            return BIG_ZERO;
        }
        let neg = self.neg != b.neg;
        let (mut r, mut carry, e) = if self.m >= b.m {
            (self.m, false, self.e - b.e)
        } else {
            (self.m << 1, self.m >> 127 == 1, self.e - b.e - 1)
        };
        let mut q: u128 = 0;
        for _ in 0..128 {
            q <<= 1;
            if carry || r >= b.m {
                r = r.wrapping_sub(b.m);
                q |= 1;
            }
            carry = r >> 127 == 1;
            r <<= 1;
        }
        Big { neg, e, m: q }
    }

    fn div_small(self, n: u64) -> Big {
        let n = n as u128;
        let q = self.m / n;
        let r = self.m % n;
        let lz = q.leading_zeros();
        Big {
            neg: self.neg,
            e: self.e - lz as i32,
            m: (q << lz) | ((r << lz) / n),
        }
    }

    /// An `f64` near the value (for seeds).
    fn approx(&self) -> f64 {
        if self.is_zero() {
            return 0.0;
        }
        let top = (self.m >> 64) as u64 as f64; // in [2^63, 2^64)
        let v = top * 2f64.powi(self.e - 63);
        if self.neg { -v } else { v }
    }

    fn from_f64(x: f64) -> Big {
        let u = unpack(&ext_from_f64(x));
        Big::from_unpacked(&u)
    }

    /// `sqrt` of a positive value: Newton on `1/sqrt`, then one multiply.
    fn sqrt(self) -> Big {
        if self.is_zero() {
            return BIG_ZERO;
        }
        // Keep the exponent even so the seed and the iterations stay near 1.
        let half = self.e.div_euclid(2);
        let x = Big {
            e: self.e - 2 * half,
            ..self
        }; // in [1, 4)
        let mut y = Big::from_f64(1.0 / x.approx().sqrt());
        let three = Big::from_u64(3);
        for _ in 0..3 {
            y = y.mul(three.sub(x.mul(y).mul(y))).scale2(-1);
        }
        x.mul(y).scale2(half)
    }

    /// Exponent of the leading bit (`value` is in `[2^lead, 2^(lead+1))`).
    fn lead(&self) -> i32 {
        self.e
    }

    /// Rounds to an extended value under `cw` (the result is inexact).
    fn to_ext(self, cw: u16) -> Ext80 {
        if self.is_zero() {
            return zero(self.neg);
        }
        round_pack(self.neg, self.e, self.m, true, precision_of(cw), rc_of(cw))
    }
}

/// Sums a series until the next term falls 140 bits below the running sum.
fn negligible(term: &Big, sum: &Big) -> bool {
    term.is_zero() || term.lead() < sum.lead() - 140
}

/// `e^z - 1` for `|z| < 1`.
fn big_expm1(z: Big) -> Big {
    if z.is_zero() {
        return z;
    }
    let mut term = z;
    let mut sum = z;
    let mut n = 2u64;
    loop {
        term = term.mul(z).div_small(n);
        if negligible(&term, &sum) {
            return sum;
        }
        sum = sum.add(term);
        n += 1;
    }
}

/// `ln v` for a positive `v`.
fn big_ln(v: Big) -> Big {
    // v = f * 2^k with f in [1/sqrt2, sqrt2).
    let mut k = v.e;
    let mut f = Big {
        neg: false,
        e: 0,
        m: v.m,
    };
    if f.m > SQRT2_M {
        f = f.scale2(-1);
        k += 1;
    }
    let one = Big::from_u64(1);
    let s = f.sub(one).div(f.add(one));
    let mut sum = s;
    if !s.is_zero() {
        let s2 = s.mul(s);
        let mut power = s;
        let mut j = 3u64;
        loop {
            power = power.mul(s2);
            let term = power.div_small(j);
            if negligible(&term, &sum) {
                break;
            }
            sum = sum.add(term);
            j += 2;
        }
    }
    let atanh2 = sum.scale2(1);
    if k == 0 {
        return atanh2;
    }
    let kb = Big::from_u64(k.unsigned_abs() as u64);
    let kb = if k < 0 { kb.neg() } else { kb };
    kb.mul(Big::ln2()).add(atanh2)
}

/// `atan t` for `0 <= t <= 1`.
fn big_atan_unit(t: Big) -> Big {
    if t.is_zero() {
        return t;
    }
    let one = Big::from_u64(1);
    // Three halvings of the angle: t <- t / (1 + sqrt(1 + t^2)).
    let mut t = t;
    for _ in 0..3 {
        t = t.div(one.add(one.add(t.mul(t)).sqrt()));
    }
    let t2 = t.mul(t);
    let mut sum = t;
    let mut power = t;
    let mut j = 3u64;
    let mut negative = true;
    loop {
        power = power.mul(t2);
        let term = power.div_small(j);
        if negligible(&term, &sum) {
            break;
        }
        sum = if negative {
            sum.sub(term)
        } else {
            sum.add(term)
        };
        negative = !negative;
        j += 2;
    }
    sum.scale2(3)
}

/// `sin r` and `cos r` by their Taylor series.
fn big_sin(r: Big) -> Big {
    if r.is_zero() {
        return r;
    }
    let r2 = r.mul(r).neg();
    let mut term = r;
    let mut sum = r;
    let mut n = 2u64;
    loop {
        term = term.mul(r2).div_small(n * (n + 1));
        if negligible(&term, &sum) {
            return sum;
        }
        sum = sum.add(term);
        n += 2;
    }
}

fn big_cos(r: Big) -> Big {
    let one = Big::from_u64(1);
    if r.is_zero() {
        return one;
    }
    let r2 = r.mul(r).neg();
    let mut term = one;
    let mut sum = one;
    let mut n = 1u64;
    loop {
        term = term.mul(r2).div_small(n * (n + 1));
        if negligible(&term, &sum) {
            return sum;
        }
        sum = sum.add(term);
        n += 2;
    }
}

// ---------------------------------------------------------------------------------------------
// The transcendental instructions.
// ---------------------------------------------------------------------------------------------

/// `F2XM1`: `2^x - 1`, defined for `|x| <= 1`.
pub(crate) fn ext_f2xm1(x: &Ext80, cw: u16) -> Ext80 {
    let u = unpack(x);
    match u.class {
        Class::Zero => return *x,
        Class::Nan => return indefinite(),
        Class::Inf => return if u.neg { ext_chs(&ext_one(), cw) } else { *x },
        Class::Finite => {}
    }
    f2xm1_big(&u).to_ext(cw)
}

/// `2^x - 1` of a finite nonzero operand in 128 bits.
fn f2xm1_big(u: &Unpacked) -> Big {
    big_expm1(Big::from_unpacked(u).mul(Big::ln2()))
}

/// `log2 x` of a finite positive operand in 128 bits.
fn log2_big(xu: &Unpacked) -> Big {
    big_ln(Big::from_unpacked(xu)).div(Big::ln2())
}

/// `FYL2X`: `y * log2(x)`, `x > 0`.
pub(crate) fn ext_fyl2x(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
    let (yu, xu) = (unpack(y), unpack(x));
    if yu.class == Class::Nan || xu.class == Class::Nan || xu.neg && xu.class != Class::Zero {
        return indefinite();
    }
    match (xu.class, yu.class) {
        (Class::Zero, Class::Zero) => return indefinite(),
        (Class::Zero, _) => return inf(!yu.neg),
        (Class::Inf, Class::Zero) => return indefinite(),
        (Class::Inf, _) => return inf(yu.neg),
        (_, Class::Inf) => {
            // log2(x) sign decides; x == 1 gives an invalid 0 * inf.
            let one = xu.exp == 0 && xu.sig == 1 << 63;
            if one {
                return indefinite();
            }
            return inf(yu.neg != (xu.exp < 0));
        }
        _ => {}
    }
    // An exact power of two has an integer logarithm: the product then rounds once, exactly.
    if xu.sig == 1 << 63 {
        if xu.exp == 0 {
            return zero(yu.neg);
        }
        if yu.class == Class::Zero {
            return zero(yu.neg != (xu.exp < 0));
        }
        let k = ext_from_f64(xu.exp as f64);
        return ext_mul(y, &k, cw);
    }
    if yu.class == Class::Zero {
        return zero(yu.neg != (xu.exp < 0));
    }
    Big::from_unpacked(&yu).mul(log2_big(&xu)).to_ext(cw)
}

/// `FYL2XP1`: `y * log2(1 + x)`, defined for `|x| < 1 - sqrt(2)/2`.
pub(crate) fn ext_fyl2xp1(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
    let (yu, xu) = (unpack(y), unpack(x));
    if yu.class != Class::Finite && yu.class != Class::Zero
        || xu.class != Class::Finite && xu.class != Class::Zero
    {
        return indefinite();
    }
    if xu.class == Class::Zero || yu.class == Class::Zero {
        return zero(yu.neg != xu.neg);
    }
    fyl2xp1_big(&yu, &xu).to_ext(cw)
}

/// `y * log2(1 + x)` of finite nonzero operands in 128 bits.
fn fyl2xp1_big(yu: &Unpacked, xu: &Unpacked) -> Big {
    let one = Big::from_u64(1);
    let xb = Big::from_unpacked(xu);
    // ln(1+x) = 2 atanh(x / (2 + x)), without forming 1 + x.
    let s = xb.div(one.scale2(1).add(xb));
    let s2 = s.mul(s);
    let mut sum = s;
    let mut power = s;
    let mut j = 3u64;
    loop {
        power = power.mul(s2);
        let term = power.div_small(j);
        if negligible(&term, &sum) {
            break;
        }
        sum = sum.add(term);
        j += 2;
    }
    let log2 = sum.scale2(1).div(Big::ln2());
    Big::from_unpacked(yu).mul(log2)
}

/// `FPATAN`: the angle of the point `(x, y)`, i.e. `atan(y / x)` placed in the quadrant of the
/// operands' signs (`y` is `ST(1)`, `x` is `ST(0)`).
pub(crate) fn ext_fpatan(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
    let (yu, xu) = (unpack(y), unpack(x));
    if yu.class == Class::Nan || xu.class == Class::Nan {
        return indefinite();
    }
    let pi = Big::pi();
    let angle = match (yu.class, xu.class) {
        (Class::Zero, _) => {
            if !xu.neg {
                return zero(yu.neg);
            }
            pi
        }
        (_, Class::Zero) => pi.scale2(-1),
        (Class::Inf, Class::Inf) => {
            if xu.neg {
                pi.mul(Big::from_u64(3)).scale2(-2)
            } else {
                pi.scale2(-2)
            }
        }
        (Class::Inf, _) => pi.scale2(-1),
        (_, Class::Inf) => {
            if !xu.neg {
                return zero(yu.neg);
            }
            pi
        }
        _ => fpatan_magnitude(&yu, &xu),
    };
    let angle = if yu.neg { angle.neg() } else { angle };
    angle.to_ext(cw)
}

/// The magnitude of `FPATAN`'s angle for finite nonzero operands, in 128 bits.
fn fpatan_magnitude(yu: &Unpacked, xu: &Unpacked) -> Big {
    let pi = Big::pi();
    let (a, b) = (Big::from_unpacked(yu), Big::from_unpacked(xu));
    let (a, b) = (Big { neg: false, ..a }, Big { neg: false, ..b });
    let first = if (yu.exp, yu.sig) <= (xu.exp, xu.sig) {
        big_atan_unit(a.div(b))
    } else {
        pi.scale2(-1).sub(big_atan_unit(b.div(a)))
    };
    if xu.neg { pi.sub(first) } else { first }
}

/// The operand of `FSIN`/`FCOS`/`FPTAN` as a [`Big`], or the special result.
fn trig_operand(x: &Ext80) -> Result<Big, Ext80> {
    let u = unpack(x);
    match u.class {
        Class::Zero => Err(*x),
        Class::Nan | Class::Inf => Err(indefinite()),
        Class::Finite => Ok(Big::from_unpacked(&u)),
    }
}

/// `FSIN`.
#[cfg(test)]
pub(crate) fn ext_sin(x: &Ext80, cw: u16) -> Ext80 {
    match trig_operand(x) {
        Err(special) => special,
        Ok(r) => big_sin(r).to_ext(cw),
    }
}

/// `FCOS`.
#[cfg(test)]
pub(crate) fn ext_cos(x: &Ext80, cw: u16) -> Ext80 {
    if unpack(x).class == Class::Zero {
        return ext_one();
    }
    match trig_operand(x) {
        Err(special) => special,
        Ok(r) => big_cos(r).to_ext(cw),
    }
}

/// `FPTAN` (the tangent; the instruction's pushed `1.0` is not returned).
pub(crate) fn ext_tan(x: &Ext80, cw: u16) -> Ext80 {
    match trig_operand(x) {
        Err(special) => special,
        Ok(r) => big_sin(r).div(big_cos(r)).to_ext(cw),
    }
}

// ---------------------------------------------------------------------------------------------
// The exact values with tail bits: the x87 atlas's reference (dc-r5jsp).
// ---------------------------------------------------------------------------------------------

/// The value a transcendental instruction approximates, to 128 bits: the reference of the x87
/// atlas's interval probe (docs/x87-atlas/HARNESS.md, section 5). The magnitude is
/// `(floor + tail / 2^64) * 2^(exp - 63)`: `floor` is the magnitude cut to 64 significant bits
/// (top bit set), `tail` the next 64 bits, so one unit of `tail` is 2^-64 of the unit in the last
/// place of a 64-bit result.
///
/// `exact` is set where the value is known exactly (an integer logarithm times `y`). Otherwise it
/// comes from the 128-bit software float the rounded instructions above use, and carries that
/// arithmetic's error: below [`EXACT128_TAIL_ERROR`] units of `tail`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exact128 {
    pub neg: bool,
    pub exp: i32,
    pub floor: u64,
    pub tail: u64,
    pub exact: bool,
}

/// The bound on the error of an [`Exact128`] that is not `exact`, in units of its `tail`
/// (2^-64 of a 64-bit unit in the last place, so 64 units are 2^-58 of that unit). Measured
/// against an independent evaluation at 90 decimal digits (Python `decimal`: its `ln` and `exp`,
/// and plain series for atan, sin and cos) on 59,914 operands over each instruction's range
/// (docs/x87-atlas/HARNESS.md, section 5): the largest errors were 21 units (FYL2X), 19
/// (F2XM1), 18 (FYL2XP1), 7 (FPTAN), 5 (FPATAN), 4 (FSIN, FCOS). The bound is three times the
/// largest.
#[allow(dead_code)] // read by tools/x87-atlas
pub const EXACT128_TAIL_ERROR: u64 = 64;

#[allow(dead_code)] // read by tools/x87-atlas
impl Exact128 {
    fn from_big(b: Big, exact: bool) -> Exact128 {
        Exact128 {
            neg: b.neg,
            exp: b.e,
            floor: (b.m >> 64) as u64,
            tail: b.m as u64,
            exact,
        }
    }

    /// The value rounded once under `cw`: what the software x87 answers.
    pub fn round(&self, cw: u16) -> Ext80 {
        let m = (self.floor as u128) << 64 | self.tail as u128;
        round_pack(
            self.neg,
            self.exp,
            m,
            !self.exact,
            precision_of(cw),
            rc_of(cw),
        )
    }
}

/// The finite nonzero operand of a one-operand transcendental, or `None`.
fn finite_operand(x: &Ext80) -> Option<Unpacked> {
    let u = unpack(x);
    (u.class == Class::Finite).then_some(u)
}

/// `F2XM1`'s exact value for a finite nonzero operand.
#[allow(dead_code)] // read by tools/x87-atlas
pub fn exact_f2xm1(x: &Ext80) -> Option<Exact128> {
    finite_operand(x).map(|u| Exact128::from_big(f2xm1_big(&u), false))
}

/// `FYL2X`'s exact value for finite nonzero `y` and a finite positive `x` other than 1.
#[allow(dead_code)] // read by tools/x87-atlas
pub fn exact_fyl2x(y: &Ext80, x: &Ext80) -> Option<Exact128> {
    let (yu, xu) = (finite_operand(y)?, finite_operand(x)?);
    if xu.neg || xu.sig == 1 << 63 && xu.exp == 0 {
        return None;
    }
    let yb = Big::from_unpacked(&yu);
    if xu.sig == 1 << 63 {
        // An integer logarithm: the product has at most 80 bits.
        let k = Big::from_u64(xu.exp.unsigned_abs() as u64);
        let k = if xu.exp < 0 { k.neg() } else { k };
        return Some(Exact128::from_big(yb.mul(k), true));
    }
    Some(Exact128::from_big(yb.mul(log2_big(&xu)), false))
}

/// `FYL2XP1`'s exact value for finite nonzero operands.
#[allow(dead_code)] // read by tools/x87-atlas
pub fn exact_fyl2xp1(y: &Ext80, x: &Ext80) -> Option<Exact128> {
    let (yu, xu) = (finite_operand(y)?, finite_operand(x)?);
    Some(Exact128::from_big(fyl2xp1_big(&yu, &xu), false))
}

/// `FPATAN`'s exact value for finite nonzero operands (`y` is `ST(1)`, `x` is `ST(0)`).
#[allow(dead_code)] // read by tools/x87-atlas
pub fn exact_fpatan(y: &Ext80, x: &Ext80) -> Option<Exact128> {
    let (yu, xu) = (finite_operand(y)?, finite_operand(x)?);
    let angle = fpatan_magnitude(&yu, &xu);
    Some(Exact128::from_big(
        if yu.neg { angle.neg() } else { angle },
        false,
    ))
}

/// `FPTAN`'s exact value (the tangent) for a finite nonzero operand: from 1 in magnitude the
/// operand is reduced by pi/2 (`reduce_half_pi`), and the tangent of the remainder, or minus
/// its cotangent for an odd multiple, is taken.
#[allow(dead_code)] // read by tools/x87-atlas
pub fn exact_tan(x: &Ext80) -> Option<Exact128> {
    let u = finite_operand(x)?;
    if u.exp < 0 {
        let r = Big::from_unpacked(&u);
        return Some(Exact128::from_big(big_sin(r).div(big_cos(r)), false));
    }
    let (r, odd) = reduce_half_pi(&u);
    let (s, c) = (big_sin(r), big_cos(r));
    let t = if odd { c.div(s).neg() } else { s.div(c) };
    Some(Exact128::from_big(if u.neg { t.neg() } else { t }, false))
}

/// pi/2 times 2^320, rounded down, as six 64-bit words (least significant first); pi from
/// Machin's formula at 460 bits (its top 128 bits are `PI_M`).
const HALF_PI_320: [u64; 6] = [
    0xa294_10f3_1c68_09bb,
    0x0417_7d4c_7627_3644,
    0x5204_9c11_14cf_98e8,
    0x898c_c517_01b8_39a2,
    0x921f_b544_42d1_8469,
    0x1,
];

/// `|x|` (exponent 0 to 62) reduced by pi/2 in 384-bit integer arithmetic at scale 2^-320: the
/// remainder `r = |x| - k pi/2` with `|r| <= pi/4` (to about 126 bits, absolute error below
/// 2^-250) and whether `k` is odd.
fn reduce_half_pi(u: &Unpacked) -> (Big, bool) {
    type W = [u64; 6];
    let shl = |v: u64, sh: u32| -> W {
        let mut w = [0u64; 6];
        let (i, b) = ((sh / 64) as usize, sh % 64);
        w[i] |= v << b;
        if b > 0 && i + 1 < 6 {
            w[i + 1] |= v >> (64 - b);
        }
        w
    };
    let mul = |a: &W, k: u64| -> W {
        let mut w = [0u64; 6];
        let mut carry = 0u128;
        for i in 0..6 {
            let p = a[i] as u128 * k as u128 + carry;
            w[i] = p as u64;
            carry = p >> 64;
        }
        debug_assert!(carry == 0);
        w
    };
    let less = |a: &W, b: &W| -> bool {
        for i in (0..6).rev() {
            if a[i] != b[i] {
                return a[i] < b[i];
            }
        }
        false
    };
    let sub = |a: &W, b: &W| -> W {
        let mut w = [0u64; 6];
        let mut borrow = 0u64;
        for i in 0..6 {
            let (d1, b1) = a[i].overflowing_sub(b[i]);
            let (d2, b2) = d1.overflowing_sub(borrow);
            w[i] = d2;
            borrow = (b1 || b2) as u64;
        }
        w
    };
    let x = shl(u.sig, (u.exp + 257) as u32);
    let mut half = [0u64; 6];
    for i in 0..6 {
        half[i] = (HALF_PI_320[i] >> 1) | if i + 1 < 6 { HALF_PI_320[i + 1] << 63 } else { 0 };
    }
    // k from the 128-bit quotient |x| / (pi/2), then corrected to the nearest multiple.
    let q = Big::from_unpacked(&Unpacked { neg: false, ..*u }).div(Big::pi().scale2(-1));
    let mut k: u64 = if q.e < 0 {
        0
    } else {
        let int = q.m >> (127 - q.e);
        let frac_half = (q.m >> (126 - q.e)) & 1;
        (int + frac_half) as u64
    };
    let (neg, r) = loop {
        let kp = mul(&HALF_PI_320, k);
        let (neg, r) = if less(&x, &kp) { (true, sub(&kp, &x)) } else { (false, sub(&x, &kp)) };
        if !less(&half, &r) {
            break (neg, r);
        }
        if neg { k -= 1 } else { k += 1 }
    };
    // The remainder's top 128 bits as a Big: value r * 2^-320.
    let top = (0..6).rev().find(|&i| r[i] != 0);
    let Some(top) = top else {
        return (BIG_ZERO, k & 1 == 1);
    };
    let lz = r[top].leading_zeros();
    let p = top as i32 * 64 + 63 - lz as i32; // bit index of the leading one
    let mut m: u128 = 0;
    for i in (0..6).rev() {
        let bit_lo = i as i32 * 64;
        let sh = 127 - (p - bit_lo); // where limb i's bit 0 lands in m
        if sh >= 128 || sh <= -64 {
            continue;
        }
        m |= if sh >= 0 { (r[i] as u128) << sh } else { (r[i] as u128) >> -sh };
    }
    (Big { neg, e: p - 320, m }, k & 1 == 1)
}

/// `FSIN`'s exact value for a finite nonzero operand.
#[allow(dead_code)] // read by tools/x87-atlas
pub fn exact_sin(x: &Ext80) -> Option<Exact128> {
    let r = Big::from_unpacked(&finite_operand(x)?);
    Some(Exact128::from_big(big_sin(r), false))
}

/// `FCOS`'s exact value for a finite nonzero operand.
#[allow(dead_code)] // read by tools/x87-atlas
pub fn exact_cos(x: &Ext80) -> Option<Exact128> {
    let r = Big::from_unpacked(&finite_operand(x)?);
    Some(Exact128::from_big(big_cos(r), false))
}

// ---------------------------------------------------------------------------------------------
// The vendor models (dc-gj1cr.9, docs/x87-atlas).
// ---------------------------------------------------------------------------------------------
//
// Excel's chains reach F2XM1, FYL2X, FPATAN and FPTAN. The manuals leave
// their last bits open and Intel and AMD can differ. The Intel module also
// models FSIN, FCOS, FSINCOS and FYL2XP1 for the atlas. The measurements
// by instruction and host are in docs/x87-atlas/CLAIMS.md.

/// The control word a vendor model rounds a transcendental result under. The hardware ignores
/// the precision-control field for these instructions and rounds to 64 bits: measured on
/// INTEL-6-60 (0 of 20,000 random operands differ between PC 64, 53 and 24, for each of the four;
/// docs/x87-atlas/CLAIMS.md) and documented by both vendors (SDM vol. 1 8.1.5.2, APM vol. 1
/// 6.2.3.2). Rounding control is honoured (measured on INTEL-6-60).
fn transcendental_cw(cw: u16) -> u16 {
    cw | 0x0300
}

/// Check the raw encoding before unpacking normalizes the integer bit.
/// On INTEL-6-60 an unsupported encoding wins over either NaN. Of two
/// NaNs, a quiet one wins, then the greater payload, then the positive
/// sign. Quiet the selected NaN only after comparing the significands.
fn intel_nan<const N: usize>(inputs: [&Ext80; N]) -> Option<Ext80> {
    let mut best = None;
    for x in inputs {
        let se = u16::from_le_bytes([x.0[8], x.0[9]]);
        let e = se & 0x7fff;
        if e != 0 && x.0[7] & 0x80 == 0 {
            return Some(indefinite());
        }
        if e == 0x7fff {
            let sig = u64::from_le_bytes(x.0[..8].try_into().unwrap());
            if sig != 1 << 63 {
                best = best.max(Some((sig, se >> 15 == 0)));
            }
        }
    }
    best.map(|(sig, positive)| pack_raw(!positive, 0x7fff, sig | (1 << 62)))
}

/// Round once to the extended format, including subnormal results, for
/// Intel transcendentals. The precision control field does not apply.
fn round_intel(neg: bool, e: i32, m: u128, sticky: bool, cw: u16) -> Ext80 {
    let rc = rc_of(cw);
    if e < 1 - BIAS {
        // A carry out of the 63 fraction bits makes the least normal.
        let shift = 64 + (1 - BIAS - e) as u32;
        let sig = round_shift(m, shift, sticky, neg, rc) as u64;
        return pack_raw(neg, (sig >> 63) as u16, sig);
    }
    if e > BIAS {
        return match (rc, neg) {
            (Rc::Zero, _) | (Rc::Down, false) | (Rc::Up, true) => pack_raw(neg, 0x7ffe, u64::MAX),
            _ => inf(neg),
        };
    }
    round_pack(neg, e, m, sticky, 64, rc)
}

/// `FYL2X` as `log2(x)` cut toward zero to its `bits` leading bits, multiplied by `y` exactly,
/// the product rounded once under `cw`. `bits` is between 65 and 96. The first form of
/// the Intel model: the tests show with it which recorded rows need the hardware's own steps.
#[cfg(test)]
fn fyl2x_log2_chopped(y: &Ext80, x: &Ext80, cw: u16, bits: u32) -> Ext80 {
    let (yu, xu) = (unpack(y), unpack(x));
    // Special operands, a zero, and an exact power of two (an integer logarithm) have no cut.
    if yu.class != Class::Finite || xu.class != Class::Finite || xu.neg || xu.sig == 1 << 63 {
        return ext_fyl2x(y, x, cw);
    }
    fyl2x_times_cut(&yu, log2_big(&xu), cw, bits)
}

/// log2(e) to 67 bits, nearest: the constant every path of the Intel FYL2X multiplies by.
const LOG2E_NEAR67: Big = Big { neg: false, e: 0, m: 0xB8AA_3B29_5C17_F0BB_C000_0000_0000_0000 };

/// The Intel FYL2X polynomial from 7/8 to 9/8: with `s = 2 log2(e) z` and `w = s^2`, the terms of
/// `2 log2(e) atanh(z) = s (1 + c0 w + c1 w^2 + ...)`. The fit on INTEL-6-207
/// is refined by the FYL2X and FYL2XP1 probes on INTEL-6-60 (dc-gj1cr.5 and .8).
const FYL2X_INTEL_NEAR_ONE: [Big; 6] = [
    Big { neg: false, e: -5, m: 0xA3FE_9FFD_641D_A2E9_2000_0000_0000_0000 },
    Big { neg: false, e: -9, m: 0xBD19_A0FD_6304_E869_4000_0000_0000_0000 },
    Big { neg: false, e: -12, m: 0x81CA_80C3_64DB_ADB8_4000_0000_0000_0000 },
    Big { neg: false, e: -16, m: 0xC201_14D2_C4F9_25F7_2000_0000_0000_0000 },
    Big { neg: false, e: -19, m: 0x9883_CD9D_A50F_448D_0000_0000_0000_0000 },
    Big { neg: false, e: -23, m: 0xFB5B_A9D4_787F_DCC4_0000_0000_0000_0000 },
];

/// Table correction divided by z cubed, in the unscaled quotient.
/// A minimax fit gave starting values. Measurements near both Horner
/// midpoints on INTEL-6-60 refined the two higher terms (dc-gj1cr.5, .8).
const FYL2X_INTEL_TABLE: [Big; 3] = [
    Big { neg: false, e: -1, m: 0xF638_4EE1_D025_0F82_2000_0000_0000_0000 },
    Big { neg: false, e: -1, m: 0x93BB_6280_C94B_A617_A000_0000_0000_0000 },
    Big { neg: false, e: -2, m: 0xD310_F370_F269_E25C_0000_0000_0000_0000 },
];

/// `log2((2j + 65) / 64)`: the Intel FYL2X table, one entry for each 1/32 of `[1, 2)`.
const FYL2X_INTEL_LOG2: [Big; 32] = [
    Big { neg: false, e: -6, m: 0xB73C_B42E_1691_4C53_713F_108C_0857_CA30 },
    Big { neg: false, e: -4, m: 0x8759_C4FD_14FC_D59E_7BA5_D5CC_C90B_8336 },
    Big { neg: false, e: -4, m: 0xDE42_1205_6D5D_D31D_962D_3728_CBD5_C3CB },
    Big { neg: false, e: -3, m: 0x9957_4F13_C570_D0FA_8F96_03AD_3A5D_326D },
    Big { neg: false, e: -3, m: 0xC261_5E81_781D_97EE_9124_773B_1D4A_B87C },
    Big { neg: false, e: -3, m: 0xEA4F_7261_92CB_7E47_A5AB_2811_D02A_20E0 },
    Big { neg: false, e: -2, m: 0x8898_3ED6_985B_AE58_4B82_D3CA_D274_FE0D },
    Big { neg: false, e: -2, m: 0x9B89_2675_266F_66CC_899B_64B0_3F72_30DD },
    Big { neg: false, e: -2, m: 0xAE00_D1CF_DEB4_3CFD_0058_9050_345D_6E89 },
    Big { neg: false, e: -2, m: 0xC005_2B18_B0E2_A195_75B0_4FA6_FBD6_446C },
    Big { neg: false, e: -2, m: 0xD19B_B053_FB02_84EB_E206_BCBC_F62D_8FEE },
    Big { neg: false, e: -2, m: 0xE2C9_7D69_4ADA_B3F3_F72A_5777_9986_29E0 },
    Big { neg: false, e: -2, m: 0xF393_550F_3AA6_9062_8CF0_97A3_8899_9ABD },
    Big { neg: false, e: -1, m: 0x81FE_D45C_BCCB_F99C_A1A3_202B_3D68_F965 },
    Big { neg: false, e: -1, m: 0x8A06_4FD5_0F2A_1CF0_AD29_518B_0252_C225 },
    Big { neg: false, e: -1, m: 0x91E2_0EA1_393E_4040_7663_0D4C_409D_D918 },
    Big { neg: false, e: -1, m: 0x9993_E355_A4E5_3643_5C90_2FD2_1101_093A },
    Big { neg: false, e: -1, m: 0xA11D_83F4_C355_4B38_3B0E_8A55_626C_3262 },
    Big { neg: false, e: -1, m: 0xA880_8C38_4547_C6EF_4A49_BC59_1348_F145 },
    Big { neg: false, e: -1, m: 0xAFBE_7FA0_F04D_75C6_58D6_02E6_6B04_D3B6 },
    Big { neg: false, e: -1, m: 0xB6D8_CB53_B0CA_4ECB_EF83_F1AB_5130_C34C },
    Big { neg: false, e: -1, m: 0xBDD0_C7C9_A817_204F_55BB_F90C_E3F6_815B },
    Big { neg: false, e: -1, m: 0xC4A7_BA58_377C_5A03_7516_3EC8_D562_42F9 },
    Big { neg: false, e: -1, m: 0xCB5E_D695_65AF_AF7F_6248_A98A_36F8_173B },
    Big { neg: false, e: -1, m: 0xD1F7_3F9C_70C0_F683_CC68_D510_B4A2_B099 },
    Big { neg: false, e: -1, m: 0xD872_0935_E643_5EBD_376A_70D8_49AE_77DC },
    Big { neg: false, e: -1, m: 0xDED0_38E6_33F3_6DA8_B6F0_409B_369A_ACC0 },
    Big { neg: false, e: -1, m: 0xE512_C6E5_4998_B1AF_F71C_8605_583D_030B },
    Big { neg: false, e: -1, m: 0xEB3A_9F01_9750_77F1_F5F0_CC82_AAA9_AD7E },
    Big { neg: false, e: -1, m: 0xF148_A170_700A_00FD_D553_3F1D_E29A_BEDE },
    Big { neg: false, e: -1, m: 0xF73D_A38D_9D4A_83EB_6E0F_93F7_A43E_479A },
    Big { neg: false, e: -1, m: 0xFD1A_708B_BE11_9B14_945C_F6BA_73D4_91EA },
];

/// A value cut toward zero to its 67 leading bits: the width of the Intel transcendentals'
/// registers.
fn cut67(b: Big) -> Big {
    Big {
        m: b.m & !((1u128 << 61) - 1),
        ..b
    }
}

/// A value rounded to 64 bits, to nearest, ties to even.
fn near64(b: Big) -> Big {
    let sig = round_shift(b.m, 64, false, b.neg, Rc::Nearest);
    if sig >> 64 == 0 {
        Big { m: sig << 64, ..b }
    } else {
        Big {
            m: 1 << 127,
            e: b.e + 1,
            ..b
        }
    }
}

/// `s (c0 w + c1 w^2 + ...)`, `w = s^2`, in the steps the Intel processor takes: the even and
/// the odd terms apart, products cut to 67 bits (the fourth power keeps all 67), sums rounded
/// to 64.
fn fyl2x_intel_series(s: Big) -> Big {
    let s64 = Big { m: s.m >> 64 << 64, ..s };
    let w = near64(s.mul(s64));
    let w2 = cut67(w.mul(w));
    let c = &FYL2X_INTEL_NEAR_ONE;
    let even = intel_poly(w2, &[c[0], c[2], c[4]]);
    let odd = intel_poly(w2, &[c[1], c[3], c[5]]);
    let q = near64(cut67(w.mul(even)).add(cut67(w2.mul(odd))));
    s.mul(q)
}

/// `log2(x)` as the Intel FYL2X forms it before it multiplies by `y`: 67 bits, `x` positive,
/// finite and not 1. Found on INTEL-6-207, where the choice of `y` makes every one of those 67
/// bits visible. INTEL-6-60 probes of the near-one path refine the fourth
/// power and the coefficients (dc-gj1cr.5 and .8, docs/x87-atlas/CLAIMS.md).
/// The table path uses the unscaled quotient for the correction.
fn fyl2x_intel_log2(x: &Unpacked) -> Big {
    let one = Big::from_u64(1);
    let near_one = (x.exp == -1 && x.sig >= 0xE000_0000_0000_0000)
        || (x.exp == 0 && x.sig < 0x9000_0000_0000_0000);
    let arg = Big::from_unpacked(x);
    if near_one {
        fyl2x_intel_near_one(arg.sub(one), arg.add(one))
    } else {
        fyl2x_intel_table(arg)
    }
}

/// For log2(1 + f) take the full f in the first product. The reduction
/// uses the difference between the supplied denominator and two.
fn fyl2x_intel_near_one(f: Big, denominator: Big) -> Big {
    let a = cut67(f.mul(LOG2E_NEAR67));
    let z = denominator.sub(Big::from_u64(2)).div(denominator);
    let s = cut67(a.sub(a.mul(z)));
    cut67(s.add(fyl2x_intel_series(s)))
}

/// x = 2^k m. The middle c of m's 1/32 of [1, 2) gives z = (m - c) / (m + c)
/// in 64-bit steps. log2(m) = log2(c) + 2 log2(e) atanh(z).
fn fyl2x_intel_table(x: Big) -> Big {
    let m = Big { e: 0, ..x };
    let j = (m.m >> 122) as usize & 31;
    let c = Big::from_u64(2 * j as u64 + 65).scale2(-6);
    let z = near64(m.sub(c).div(near64(m.add(c))));
    let b = if z.is_zero() {
        z
    } else {
        let s = cut67(z.mul(LOG2E_NEAR67).scale2(1));
        let w = cut67(z.mul(z));
        let q = cut67(w.mul(intel_poly(w, &FYL2X_INTEL_TABLE)));
        near64(s.add(cut67(z.mul(q))))
    };
    let k = Big::from_u64(x.e.unsigned_abs() as u64);
    let table = FYL2X_INTEL_LOG2[j].add(if x.e < 0 { k.neg() } else { k });
    // The table's part below its 67 bits joins the small term first.
    let high = cut67(table);
    cut67(high.add(cut67(table.sub(high).add(b))))
}

/// The Intel FYL2X: [`fyl2x_intel_log2`] times `y` exactly, rounded once.
fn fyl2x_intel(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
    if let Some(nan) = intel_nan([y, x]) {
        return nan;
    }
    let (yu, xu) = (unpack(y), unpack(x));
    let one = xu.exp == 0 && xu.sig == 1 << 63;
    if yu.class != Class::Finite || xu.class != Class::Finite || xu.neg || one {
        return ext_fyl2x(y, x, cw);
    }
    fyl2x_times_intel(&yu, fyl2x_intel_log2(&xu), cw)
}

/// Intel FYL2XP1. Near zero, forming 2 + x at 67 bits can lose low bits
/// of x before the division. From 1/8 in magnitude, 1 + x goes straight
/// into the FYL2X table, with all 67 bits retained (dc-gj1cr.8).
fn fyl2xp1_intel(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
    if let Some(nan) = intel_nan([y, x]) {
        return nan;
    }
    let (yu, xu) = (unpack(y), unpack(x));
    if yu.class == Class::Inf || xu.class == Class::Inf {
        if xu.class == Class::Inf && xu.neg || yu.class == Class::Zero || xu.class == Class::Zero {
            return indefinite();
        }
        return inf(yu.neg != xu.neg);
    }
    if yu.class == Class::Zero || xu.class == Class::Zero {
        return zero(yu.neg != xu.neg);
    }
    if xu.neg && xu.exp >= 0 {
        // Beyond the documented range Intel returns x for x <= -1.
        return *x;
    }
    let f = Big::from_unpacked(&xu);
    let log2 = if xu.exp < -3 {
        let denominator = cut67(big_add_exact(Big::from_u64(2), f).0);
        fyl2x_intel_near_one(f, denominator)
    } else {
        fyl2x_intel_table(cut67(Big::from_u64(1).add(f)))
    };
    fyl2x_times_intel(&yu, log2, cw)
}

/// `log2` cut toward zero to its `bits` leading bits, times `y` exactly, rounded once.
fn fyl2x_times_cut(yu: &Unpacked, log2: Big, cw: u16, bits: u32) -> Ext80 {
    let (e, m, sticky) = fyl2x_product(yu, log2, bits);
    round_pack(yu.neg != log2.neg, e, m, sticky, precision_of(cw), rc_of(cw))
}

fn fyl2x_times_intel(yu: &Unpacked, log2: Big, cw: u16) -> Ext80 {
    let (e, m, sticky) = fyl2x_product(yu, log2, 67);
    round_intel(yu.neg != log2.neg, e, m, sticky, cw)
}

/// Normalized exponent, significand and sticky bit before the final rounding.
fn fyl2x_product(yu: &Unpacked, log2: Big, bits: u32) -> (i32, u128, bool) {
    // The cut logarithm is `l * 2^(log2.e + 1 - bits)`, `l` an integer of `bits` bits.
    let l = log2.m >> (128 - bits);
    // The exact product `yu.sig * l`, up to `64 + bits` bits, as two 128-bit halves.
    let (l1, l0) = (l >> 32, l & 0xffff_ffff);
    let (a, b) = (yu.sig as u128 * l1, yu.sig as u128 * l0);
    let (low, carry) = (a << 32).overflowing_add(b);
    let high = (a >> 96) + carry as u128;
    let (m, sticky, top) = if high == 0 {
        let lz = low.leading_zeros();
        (low << lz, false, 127 - lz as i32)
    } else {
        let lz = high.leading_zeros();
        (
            (high << lz) | (low >> (128 - lz)),
            low << lz != 0,
            255 - lz as i32,
        )
    };
    // value = product * 2^(yu.exp - 63 + log2.e + 1 - bits), leading bit at `top`.
    let e = top + yu.exp + log2.e - 62 - bits as i32;
    (e, m, sticky)
}

/// Round a Big intermediate to 68 significant bits, nearest-even.
fn round_big68(value: Big) -> Big {
    let sig = round_shift(value.m, 60, false, value.neg, Rc::Nearest);
    if sig >> 68 == 0 {
        Big { m: sig << 60, ..value }
    } else {
        Big {
            m: sig << 59,
            e: value.e + 1,
            ..value
        }
    }
}

/// The AMD logarithm correction uses atanh(z) / z ≈ 1 + w P(w) / Q(w),
/// w = z². Coefficients are (sign, exponent, 68-bit significand), constant
/// first. Q is monic. See docs/x87-atlas/CLAIMS.md (dc-gj1cr.5).
const FYL2X_AMD_P: [(bool, i32, u128); 4] = [
    (false, 3, 0xc_26e8_16f1_ba91_69fc),
    (true, 4, 0x9_54e2_07fd_49a5_0ec0),
    (false, 3, 0x8_01d4_f197_e473_78a3),
    (true, -1, 0xd_515d_5cad_d2be_6851),
];
const FYL2X_AMD_Q: [(bool, i32, u128); 5] = [
    (false, 5, 0x9_1d2e_1135_4bed_126e),
    (true, 6, 0x9_bb9d_be5a_c139_0104),
    (false, 5, 0xd_c761_0746_2b92_f7d5),
    (true, 3, 0xe_5930_2478_22cd_feb4),
    (false, 0, 0x8_0000_0000_0000_0000),
];

/// AMD-23-1 FYL2X. Reduce x to f × 2^k with f near 1. The correction
/// reuses the rounded linear term before the addition of k. All steps
/// through the completed logarithm round to nearest at 68 bits.
fn fyl2x_amd(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
    let (yu, xu) = (unpack(y), unpack(x));
    if yu.class != Class::Finite || xu.class != Class::Finite || xu.neg || xu.sig == 1 << 63 {
        return ext_fyl2x(y, x, cw);
    }
    let half = i32::from((xu.sig as u128) << 64 > SQRT2_M);
    let k = xu.exp + half;
    let f = Fp68 {
        e: -half,
        ..Fp68::from_unpacked(&xu)
    };
    let one = Fp68 {
        neg: false,
        e: 0,
        m: 1 << 67,
    };
    let z = f.sub_rn(one).div_rn(f.add_rn(one));
    let w = z.mul_rn(z);
    let linear = z.mul_rn(Fp68 {
        neg: false,
        e: 1,
        m: LOG2E_NEAR67.m >> 60,
    });
    let numerator = linear.mul_rn(w).mul_rn(amd_poly(w, &FYL2X_AMD_P));
    let correction = numerator.div_rn(amd_poly(w, &FYL2X_AMD_Q));

    let integer = Big::from_u64(k.unsigned_abs() as u64);
    let lead = Fp68 {
        neg: k < 0,
        e: integer.e,
        m: integer.m >> 60,
    }
    .add_rn(linear);
    let log = lead.add_rn(correction);
    // Multiply by y exactly before applying the instruction's rounding control.
    let log2 = Big {
        neg: log.neg,
        e: log.e,
        m: log.m << 60,
    };
    fyl2x_times_cut(&yu, log2, cw, 68)
}

/// ln 2 as the Intel F2XM1 shape multiplies by it: `0xB17217F7D1CF79ABC * 2^-68`.
const LN2_F2XM1_INTEL: u128 = 0xB172_17F7_D1CF_79AB_C000_0000_0000_0000;

/// The Intel F2XM1 series below 1/4, `e^t - 1 = t + t^2/2 + c3 t^3 + ... + c12 t^12`: the odd
/// coefficients c3 to c11, 67 bits each. The INTEL-6-207 fit is refined by
/// the rounding intervals on INTEL-6-60 (dc-gj1cr.4, docs/x87-atlas/CLAIMS.md).
/// Simultaneous crossings of all four even Horner sums distinguish
/// the twelfth power from both its neighbours on the 67-bit grid.
const F2XM1_INTEL_ODD: [Big; 5] = [
    Big { neg: false, e: -3, m: 0xAAAA_AAAA_AAAA_AAB1_C000_0000_0000_0000 },
    Big { neg: false, e: -7, m: 0x8888_8888_8887_B6C4_2000_0000_0000_0000 },
    Big { neg: false, e: -13, m: 0xD00D_00D0_2C76_8832_8000_0000_0000_0000 },
    Big { neg: false, e: -19, m: 0xB8EF_1B1C_0709_8E75_6000_0000_0000_0000 },
    Big { neg: false, e: -26, m: 0xD751_6CB6_81F3_819D_0000_0000_0000_0000 },
];

/// The even coefficients c4 to c12 of the same series.
const F2XM1_INTEL_EVEN: [Big; 5] = [
    Big { neg: false, e: -5, m: 0xAAAA_AAAA_AAAA_AAB1_6000_0000_0000_0000 },
    Big { neg: false, e: -10, m: 0xB60B_60B6_0B5F_A85E_8000_0000_0000_0000 },
    Big { neg: false, e: -16, m: 0xD00D_00D0_2BA3_6DB1_4000_0000_0000_0000 },
    Big { neg: false, e: -22, m: 0x93F2_7C1D_E83A_C10D_6000_0000_0000_0000 },
    Big { neg: false, e: -29, m: 0x8F8B_6D2B_A1A2_5135_0000_0000_0000_0000 },
];

/// Horner's rule in the Intel series. Only the leading coefficient enters a product
/// at its full precision. Each subsequent sum is a 64-bit multiplier operand.
fn intel_poly(z: Big, c: &[Big]) -> Big {
    let (&last, rest) = c.split_last().expect("nonempty polynomial");
    rest.iter().rev().fold(last, |sum, &c| near64(cut67(z.mul(sum)).add(c)))
}

/// A value rounded to 64 bits, to nearest, ties away from zero.
fn away64(b: Big) -> Big {
    match (b.m >> 64) + (b.m >> 63 & 1) {
        k if k >> 64 == 1 => Big {
            m: 1 << 127,
            e: b.e + 1,
            ..b
        },
        k => Big { m: k << 64, ..b },
    }
}

/// `F2XM1` as `x * ln 2` cut toward zero to 67 bits, then `t + Q` with Q formed in 64 bits,
/// rounded once; below 2^-68 in magnitude, `x * ln 2` rounded once; from 1/4 to 1/2 the 1/64
/// table and from 1/2 to 1 the 1/32 table ([`f2xm1_table64`]). At the integer
/// endpoints 2^x - 1 needs no rounding. Outside the documented range Intel
/// leaves the finite operand unchanged.
fn f2xm1_cut67(x: &Ext80, cw: u16) -> Ext80 {
    if let Some(nan) = intel_nan([x]) {
        return nan;
    }
    let u = unpack(x);
    if u.class != Class::Finite {
        return ext_f2xm1(x, cw);
    }
    if u.exp >= 0 {
        if u.exp == 0 && u.sig == 1 << 63 {
            let one = ext_one();
            return ext_sub(&ext_scale(&one, x, cw), &one, cw);
        }
        return *x;
    }
    if u.exp >= -2 {
        return f2xm1_table64(&u, cw);
    }
    let ln2 = Big {
        neg: false,
        e: -1,
        m: LN2_F2XM1_INTEL,
    };
    // The 128-bit product is the exact one cut toward zero, so cutting it again to 67 bits is
    // the exact product cut to 67 bits.
    let t = Big::from_unpacked(&u).mul(ln2);
    if u.exp < -68 {
        // Round the product once. Even a power of two leaves all 66
        // significant bits of the constant, so a nonzero tail always
        // follows the rounding bit at the extended precision or below.
        return round_intel(t.neg, t.e, t.m, true, cw);
    }
    let t = cut67(t);
    // e^t - 1 = t + Q, Q = t^2/2 + (the odd terms) + (the even terms), in the processor's steps:
    // z = t t64 cut to 67 bits (t64: t to 64 bits, ties away from zero), the two halves of the
    // series apart, every operand of a product that is itself a sum or a product in 64 bits.
    let t64 = away64(t);
    let z = cut67(t.mul(t64));
    let odd = near64(z.mul(intel_poly(z, &F2XM1_INTEL_ODD)));
    let even = near64(z.mul(intel_poly(z, &F2XM1_INTEL_EVEN)));
    let tail = near64(cut67(z.mul(even)).add(cut67(t.mul(odd))));
    let q64 = near64(z.scale2(-1).add(tail));
    let v = t.add(q64);
    // The sum is exact when q64's last bit lies inside v's 128 bits.
    let exact = q64.e - 63 >= v.e - 127;
    round_pack(v.neg, v.e, v.m, !exact, precision_of(cw), rc_of(cw))
}

/// A 68-bit floating-point value `(-1)^neg * m * 2^(e - 67)` (`m` in `[2^67, 2^68)` when nonzero),
/// with round-to-nearest-even arithmetic, as used in the AMD family 23 transcendental models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fp68 {
    neg: bool,
    e: i32,
    m: u128,
}

impl Fp68 {
    const ZERO: Self = Self {
        neg: false,
        e: 0,
        m: 0,
    };

    fn from_unpacked(u: &Unpacked) -> Self {
        Self {
            neg: u.neg,
            e: u.exp,
            m: (u.sig as u128) << 4,
        }
    }

    fn mul_rn(self, rhs: Self) -> Self {
        if self.m == 0 || rhs.m == 0 {
            return Self::ZERO;
        }
        let (a1, a0) = (self.m >> 34, self.m & ((1 << 34) - 1));
        let (b1, b0) = (rhs.m >> 34, rhs.m & ((1 << 34) - 1));
        let p0 = a0 * b0;
        let p1 = a0 * b1 + a1 * b0 + (p0 >> 34);
        let p2 = a1 * b1 + (p1 >> 34);
        let lo68 = ((p1 & ((1 << 34) - 1)) << 34) | (p0 & ((1 << 34) - 1));
        let (mut m, guard, sticky, mut e) = if p2 >= (1u128 << 67) {
            (
                p2,
                (lo68 >> 67) & 1 != 0,
                (lo68 & ((1u128 << 67) - 1)) != 0,
                self.e + rhs.e + 1,
            )
        } else {
            (
                (p2 << 1) | (lo68 >> 67),
                (lo68 >> 66) & 1 != 0,
                (lo68 & ((1u128 << 66) - 1)) != 0,
                self.e + rhs.e,
            )
        };
        if guard && (sticky || (m & 1 != 0)) {
            m += 1;
            if m == (1u128 << 68) {
                m >>= 1;
                e += 1;
            }
        }
        Self {
            neg: self.neg ^ rhs.neg,
            e,
            m,
        }
    }

    /// Sign, exponent and normalized sum with three extra bits. The low bit
    /// includes anything shifted out, so the caller can round once at 68
    /// bits or directly to the precision of the instruction result.
    fn add_guarded(self, rhs: Self) -> (bool, i32, u128) {
        if self.m == 0 {
            return (rhs.neg, rhs.e, rhs.m << 3);
        }
        if rhs.m == 0 {
            return (self.neg, self.e, self.m << 3);
        }
        if self.e == rhs.e && self.m == rhs.m && self.neg != rhs.neg {
            return (false, 0, 0);
        }
        let (a, b) = if (self.e, self.m) >= (rhs.e, rhs.m) {
            (self, rhs)
        } else {
            (rhs, self)
        };
        let de = (a.e - b.e) as u32;
        let a_ext = a.m << 3;
        let b_ext = if de >= 71 {
            1u128
        } else if de <= 3 {
            b.m << (3 - de)
        } else {
            (b.m >> (de - 3)) | (((b.m & ((1u128 << (de - 3)) - 1)) != 0) as u128)
        };
        let mut e = a.e;
        let raw_sum = if a.neg == b.neg {
            a_ext + b_ext
        } else {
            a_ext - b_ext
        };
        let lz = raw_sum.leading_zeros();
        let norm = if lz < 57 {
            let sh = 57 - lz;
            e += sh as i32;
            (raw_sum >> sh) | (((raw_sum & ((1u128 << sh) - 1)) != 0) as u128)
        } else if lz > 57 {
            let sh = lz - 57;
            e -= sh as i32;
            raw_sum << sh
        } else {
            raw_sum
        };
        (a.neg, e, norm)
    }

    fn add_rn(self, rhs: Self) -> Self {
        let (neg, e, norm) = self.add_guarded(rhs);
        Self::from_rounded(neg, e, round_shift(norm, 3, false, neg, Rc::Nearest))
    }

    // Renormalize the carry from rounding a 68-bit significand.
    fn from_rounded(neg: bool, e: i32, m: u128) -> Self {
        let carry = (m >> 68) as i32;
        Self {
            neg,
            e: e + carry,
            m: m >> carry,
        }
    }

    fn sub_rn(self, rhs: Self) -> Self {
        self.add_rn(Self {
            neg: !rhs.neg,
            ..rhs
        })
    }

    /// Leading bits of the magnitude of a nonzero quotient, with a sticky
    /// bit for the remainder. Both callers need one extra bit for rounding.
    fn div_guarded(self, den: Self, bits: u32) -> (i32, u128, bool) {
        let (sh, e) = if self.m >= den.m {
            (bits - 1, self.e - den.e)
        } else {
            (bits, self.e - den.e - 1)
        };
        let num_hi = self.m >> (128 - sh);
        let num_lo = self.m << sh;
        let top = (num_hi << 64) | (num_lo >> 64);
        let q_top = top / den.m;
        let r_top = top % den.m;
        let r1 = (r_top << 32) | ((num_lo >> 32) & 0xffff_ffff);
        let q_mid = r1 / den.m;
        let r2 = ((r1 % den.m) << 32) | (num_lo & 0xffff_ffff);
        let q_bot = r2 / den.m;
        let rem = r2 % den.m;
        let q = (q_top << 64) | (q_mid << 32) | q_bot;
        (e, q, rem != 0)
    }

    fn div_rn(self, den: Self) -> Self {
        let (e, q, sticky) = self.div_guarded(den, 69);
        let neg = self.neg ^ den.neg;
        Self::from_rounded(neg, e, round_shift(q, 1, sticky, neg, Rc::Nearest))
    }

    fn div_to_ext(self, den: Self, cw: u16) -> Ext80 {
        let (e, q, sticky) = self.div_guarded(den, 65);
        let neg = self.neg ^ den.neg;
        round_pack(neg, e, q << 63, sticky, precision_of(cw), rc_of(cw))
    }
}

/// Evaluate a signed polynomial from its constant-first coefficients,
/// rounding each Horner product and sum separately.
fn amd_poly(z: Fp68, coefficients: &[(bool, i32, u128)]) -> Fp68 {
    coefficients
        .iter()
        .rev()
        .fold(Fp68::ZERO, |v, &(neg, e, m)| {
            v.mul_rn(z).add_rn(Fp68 { neg, e, m })
        })
}

/// AMD `F2XM1` rational `[7/6]` approximation of `tanh(x ln 2 / 2) = x P(x^2) / Q(x^2)` in 68-bit
/// round-to-nearest arithmetic, reconstructed by one division `(2 u) / (Q(x^2) - u)` rounded once
/// under `cw` (`dc-gj1cr.4`).
const F2XM1_AMD_P: [Fp68; 4] = [
    Fp68 {
        neg: false,
        e: 19,
        m: 0xebed907fcbb85b9d8,
    },
    Fp68 {
        neg: false,
        e: 13,
        m: 0xe87d6bda437afe244,
    },
    Fp68 {
        neg: false,
        e: 5,
        m: 0x9be60d47a553a74bd,
    },
    Fp68 {
        neg: false,
        e: -7,
        m: 0xca971a0ec1c941403,
    },
];

const F2XM1_AMD_Q: [Fp68; 4] = [
    Fp68 {
        neg: false,
        e: 21,
        m: 0xaa2fa223ad82d2d2d,
    },
    Fp68 {
        neg: false,
        e: 17,
        m: 0x96f2c97dddf7901af,
    },
    Fp68 {
        neg: false,
        e: 9,
        m: 0xea5c0005e3c9b59aa,
    },
    Fp68 {
        neg: false,
        e: 0,
        m: 0x80000000000000000,
    },
];

fn f2xm1_amd_rat68(x: &Ext80, cw: u16) -> Ext80 {
    let u = unpack(x);
    if u.class != Class::Finite || u.exp > 0 || (u.exp == 0 && u.sig > 1 << 63) {
        return ext_f2xm1(x, cw);
    }
    // At x = -1 the hardware returns exact -0.5 under RN, RD and RU alike (whereas at x = +1 it
    // returns 1 - 2^-64 under RD, matching the rational quotient below).
    if u.neg && u.exp == 0 && u.sig == 1 << 63 {
        return pack(true, -1, 1 << 63);
    }
    let xf = Fp68::from_unpacked(&u);
    let w = xf.mul_rn(xf);
    let pw = F2XM1_AMD_P[3]
        .mul_rn(w)
        .add_rn(F2XM1_AMD_P[2])
        .mul_rn(w)
        .add_rn(F2XM1_AMD_P[1])
        .mul_rn(w)
        .add_rn(F2XM1_AMD_P[0]);
    let num = xf.mul_rn(pw);
    let qw = F2XM1_AMD_Q[3]
        .mul_rn(w)
        .add_rn(F2XM1_AMD_Q[2])
        .mul_rn(w)
        .add_rn(F2XM1_AMD_Q[1])
        .mul_rn(w)
        .add_rn(F2XM1_AMD_Q[0]);
    let den = qw.sub_rn(num);
    Fp68 { e: num.e + 1, ..num }.div_to_ext(den, cw)
}

/// `b` rounded to nearest (ties to even) at `bits` significant bits, `bits` below 128.
fn big_round_nearest(b: Big, bits: u32) -> Big {
    if b.is_zero() {
        return b;
    }
    let sh = 128 - bits;
    let keep = b.m >> sh;
    let rem = b.m & ((1u128 << sh) - 1);
    let half = 1u128 << (sh - 1);
    let k = keep + (rem > half || (rem == half && keep & 1 == 1)) as u128;
    if k >> bits == 1 {
        Big {
            m: 1 << 127,
            e: b.e + 1,
            ..b
        }
    } else {
        Big { m: k << sh, ..b }
    }
}

/// Table correction, powers 4 and 6. The two successive midpoints of
/// a + zb and 1/2 + z RN64(a + zb) bound these on INTEL-6-60 (dc-gj1cr.4).
const F2XM1_TABLE_EVEN: [Big; 2] = [
    Big { neg: false, e: -5, m: 0xAAAA_AAAA_A72F_FFFA_8000_0000_0000_0000 },
    Big { neg: false, e: -10, m: 0xB60B_87BA_7203_9D4A_0000_0000_0000_0000 },
];

/// Powers 3, 5 and 7 fitted to rounding intervals on INTEL-6-60. See dc-gj1cr.4
/// in docs/x87-atlas/CLAIMS.md for the two separate additions to t.
const F2XM1_TABLE_ODD: [Big; 3] = [
    Big { neg: false, e: -3, m: 0xAAAA_AAAA_AAAA_AB09_E000_0000_0000_0000 },
    Big { neg: false, e: -7, m: 0x8888_8888_84A1_9DA1_8000_0000_0000_0000 },
    Big { neg: false, e: -13, m: 0xD00D_3112_71E9_E463_0000_0000_0000_0000 },
];

/// `F2XM1` from 1/4 to 1 in magnitude. For `x = s (c + r)`, c is the midpoint of
/// the interval of width 1/64 below 1/2 or 1/32 above it. Compute `T = 2^(s c) - 1`
/// to nearest at 67 bits, then add the scaled correction for `s r`.
fn f2xm1_table64(u: &Unpacked, cw: u16) -> Ext80 {
    // |x| = sig * 2^(exp - 63) with exp -2 or -1: j = sig >> 59 is floor(64 |x|) or
    // floor(32 |x|), in 16..=31, and c = (2j + 1) * 2^(exp - 5) = ((2j + 1) << 58) units.
    let j = u.sig >> 59;
    let c_units = (2 * j + 1) << 58;
    let r = u.sig as i128 - c_units as i128; // |x| - c in units of 2^(exp - 63), |r| <= 2^58
    let sr = if u.neg { -r } else { r };
    // t = s r C exactly: |r| <= 2^58 and C < 2^68, so the product fits in 126 bits.
    let t = if sr == 0 {
        BIG_ZERO
    } else {
        Big::norm(sr < 0, 127 + u.exp - 63 - 68, sr.unsigned_abs() * (LN2_F2XM1_INTEL >> 60))
    };
    let c = Big::from_u64(2 * j + 1).scale2(u.exp - 5);
    let sc = if u.neg { c.neg() } else { c };
    let tm1 = big_expm1(sc.mul(Big::ln2())); // 2^(s c) - 1
    let table = big_round_nearest(tm1, 67);
    // P is 1 + T (the 67-bit table value) rounded to nearest at 64 bits
    // (`X87.F2XM1.INTEL-6-60.VALUE-table-p`).
    let p = near64(Big::from_u64(1).add(table));
    // Here t is rounded before squaring. Add the even correction first. On a
    // midpoint its rounding depends on the low bit of t, before the odd terms.
    let t = near64(t);
    let z = cut67(t.mul(t));
    let h = intel_poly(z, &F2XM1_TABLE_EVEN);
    let h = near64(Big::from_u64(1).scale2(-1).add(cut67(z.mul(h))));
    let even = cut67(z.mul(h));
    let odd = cut67(t.mul(cut67(z.mul(intel_poly(z, &F2XM1_TABLE_ODD)))));
    let body = near64(near64(t.add(even)).add(odd));
    let (v, exact) = big_add_exact(table, cut67(p.mul(body)));
    round_pack(v.neg, v.e, v.m, !exact, precision_of(cw), rc_of(cw))
}

/// Intel FPATAN uses t - t^3 G(t^2). The minimax fits for atan(t)/t
/// were starting values. Inner roundings on INTEL-6-60 constrain the
/// direct and table coefficients on both sides at 67 bits. The two
/// direct inner sums constrain the last even and odd terms separately
/// (dc-gj1cr.6, docs/x87-atlas/CLAIMS.md).
const FPATAN_SMALL: [Big; 6] = [
    Big { neg: false, e: -2, m: 0xAAAA_AAAA_AAAA_AAA8_6000_0000_0000_0000 },
    Big { neg: true, e: -3, m: 0xCCCC_CCCC_CCCC_2D6E_6000_0000_0000_0000 },
    Big { neg: false, e: -3, m: 0x9249_2492_41F9_4892_6000_0000_0000_0000 },
    Big { neg: true, e: -4, m: 0xE38E_3897_CDEC_C592_2000_0000_0000_0000 },
    Big { neg: false, e: -4, m: 0xBA2D_C17B_C162_5DDD_0000_0000_0000_0000 },
    Big { neg: true, e: -4, m: 0x9C80_77C7_C78E_4B54_0000_0000_0000_0000 },
];
const FPATAN_TABLE: [Big; 4] = [
    Big { neg: false, e: -2, m: 0xAAAA_AAAA_AAAA_A6BE_0000_0000_0000_0000 },
    Big { neg: true, e: -3, m: 0xCCCC_CCCC_C841_1602_C000_0000_0000_0000 },
    Big { neg: false, e: -3, m: 0x9249_23C0_CA75_86F7_0000_0000_0000_0000 },
    Big { neg: true, e: -4, m: 0xE370_7E82_6711_365E_0000_0000_0000_0000 },
];

enum FpatanPath {
    Direct,
    Table,
}

/// Form the cube separately. The square uses one 64-bit copy of the argument,
/// truncated rather than rounded. The cube still uses all 67 bits of t.
fn fpatan_correction(t: Big, path: FpatanPath) -> Big {
    let t64 = Big { m: t.m >> 64 << 64, ..t };
    let z = near64(t.mul(t64));
    // Both paths cut the fourth power. Only the four-term table
    // series rounds the odd sum to 64 bits before multiplying by z.
    let table = matches!(path, FpatanPath::Table);
    let c: &[Big] = if table { &FPATAN_TABLE } else { &FPATAN_SMALL };
    let z2 = cut67(z.mul(z));
    let half = |i: usize| {
        let tail = if !table {
            near64(c[i + 2].add(cut67(z2.mul(c[i + 4]))))
        } else {
            c[i + 2]
        };
        let sum = c[i].add(cut67(z2.mul(tail)));
        if table && i == 1 { near64(sum) } else { cut67(sum) }
    };
    let g = near64(half(0).add(cut67(z.mul(half(1)))));
    cut67(cut67(t.mul(z)).mul(g))
}

/// `a + b` and whether the sum is exact. When bits of the smaller operand fall below the 128-bit
/// significand the sum returned lies strictly below the true one, so that a sticky bit rounds it
/// the right way.
fn big_add_exact(a: Big, b: Big) -> (Big, bool) {
    if a.is_zero() || b.is_zero() {
        return (a.add(b), true);
    }
    let (big, small) = if (a.e, a.m) >= (b.e, b.m) {
        (a, b)
    } else {
        (b, a)
    };
    let d = (big.e - small.e) as u32;
    let sum = a.add(b);
    if d < 128 && small.m.trailing_zeros() >= d {
        // No bit of the smaller operand is lost; a carry drops the sum's lowest bit.
        let (s, carry) = big.m.overflowing_add(small.m >> d);
        let exact = big.neg != small.neg || !carry || s & 1 == 0;
        return (sum, exact);
    }
    if big.neg == small.neg {
        (sum, false)
    } else {
        // The truncated subtrahend leaves the difference above the true value: one unit less.
        (Big::norm(sum.neg, sum.e, sum.m - 1), false)
    }
}

/// The angle of `num / den` (`0 < num <= den`, both positive) as the Intel FPATAN forms it, and
/// whether it is exact: for a ratio above 3/64, `j` the nearest integer to `32 num / den` (2 to
/// 32), `c = j/32`, the angle is `T + A` with `T = atan(c)` rounded to nearest at 67 bits, `r =
/// (num - c den) / (den + c num)` with the denominator and the quotient each cut toward zero to
/// 67 bits. A is r less its degree-nine correction, cut to 67 bits. Through 3/64
/// take the quotient cut to 67 bits less its degree-thirteen correction, omitting
/// the correction below 2^-40. Only the table path cuts the corrected angle
/// before the final addition.
fn fpatan_angle_intel(nu: &Unpacked, du: &Unpacked) -> (Big, bool) {
    let (a, b) = (
        Big::from_unpacked(&Unpacked { neg: false, ..*nu }),
        Big::from_unpacked(&Unpacked { neg: false, ..*du }),
    );
    // 64 num / den = (ns << (en - ed + 6)) / ds. Below a shift of 1
    // the ratio is under 1/32. At a midpoint use the lower centre, so
    // j is the count of odd multiples of 1/64 strictly below the ratio.
    let shift = nu.exp - du.exp + 6;
    let j = if shift < 1 {
        0
    } else {
        let num = (nu.sig as u128) << shift;
        ((num + du.sig as u128 - 1) / (2 * du.sig as u128)) as u64
    };
    if j < 2 {
        let q = cut67(a.div(b));
        if q.e < -40 {
            return (q, true);
        }
        return big_add_exact(q, fpatan_correction(q, FpatanPath::Direct).neg());
    }
    let c = Big::from_u64(j).scale2(-5);
    let table = big_round_nearest(big_atan_unit(c), 67);
    let r = cut67(a.sub(c.mul(b)).div(cut67(b.add(c.mul(a)))));
    let (angle, _) = big_add_exact(r, fpatan_correction(r, FpatanPath::Table).neg());
    big_add_exact(table, cut67(angle))
}

/// `FPATAN` of finite nonzero operands as the Intel hardware forms it: with `a` the angle of the
/// smaller of `|y|` and `|x|` over the larger (`fpatan_angle_intel`), the result is `a` itself for
/// `x > 0`, `|y| <= x`; and pi/2 less `a`, pi less `a`, or pi/2 plus `a` (a cut toward zero to 67
/// bits, pi and pi/2 rounded to nearest at 67 bits) for `|y| > x > 0`, `x < 0` with
/// `|y| <= |x|`, and `x < 0` with `|y| > |x|`. The sign is y's; the result is rounded once.
/// Return `None` for zeros and infinities. The caller has already checked for NaNs.
fn fpatan_table32(yu: &Unpacked, xu: &Unpacked, cw: u16) -> Option<Ext80> {
    if yu.class != Class::Finite || xu.class != Class::Finite {
        return None;
    }
    // pi or pi/2 rounded to nearest at 67 bits (66 and 68 bits give the same values).
    let pi67 = |k: i32| big_round_nearest(Big::pi().scale2(k), 67);
    // A very small ratio can move the result just past a rounding
    // boundary even when its last bits fall below the 128-bit sum.
    let below = (yu.exp, yu.sig) <= (xu.exp, xu.sig);
    let (v, exact) = match (xu.neg, below) {
        (false, true) => fpatan_angle_intel(yu, xu),
        (false, false) => big_add_exact(pi67(-1), cut67(fpatan_angle_intel(xu, yu).0).neg()),
        (true, true) => big_add_exact(pi67(0), cut67(fpatan_angle_intel(yu, xu).0).neg()),
        (true, false) => big_add_exact(pi67(-1), cut67(fpatan_angle_intel(xu, yu).0)),
    };
    Some(round_intel(yu.neg, v.e, v.m, !exact, cw))
}

/// Intel FPATAN uses the shared reference for zeros and infinities.
fn fpatan_intel(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
    if let Some(nan) = intel_nan([y, x]) {
        return nan;
    }
    fpatan_table32(&unpack(y), &unpack(x), cw).unwrap_or_else(|| ext_fpatan(y, x, cw))
}

/// AMD-23-1 FPATAN uses q - q³ P(q²) / Q(q²) on the smaller-to-larger
/// ratio q. The positive coefficients are (exponent, 68-bit significand),
/// constant first. Q is monic. See docs/x87-atlas/CLAIMS.md (dc-gj1cr.6).
const FPATAN_AMD_P: [(i32, u128); 8] = [
    (8, 0xf_b869_24c0_75d9_1ff3),
    (10, 0xb_64fb_eb43_caec_8d47),
    (10, 0xc_99c3_7596_f7bf_0482),
    (9, 0xd_4b6a_e36d_5b8e_3600),
    (7, 0xd_a6e5_6e03_810d_b7bc),
    (4, 0xc_4d3a_f2f7_fa83_cdcf),
    (-1, 0xe_0afb_de8c_5ae3_f30d),
    (-11, 0xa_2c53_dd69_db54_520a),
];
const FPATAN_AMD_Q: [(i32, u128); 8] = [
    (10, 0xb_ca4e_db90_5862_d89d),
    (12, 0xa_507b_f7c8_7f0c_f2c9),
    (12, 0xe_6039_18fe_a128_e022),
    (12, 0xa_2c4e_11df_337a_7260),
    (10, 0xf_6d6f_58f5_d554_d666),
    (8, 0xc_1ee8_31d4_e1ef_4356),
    (5, 0x8_ad3b_33eb_2b2e_3522),
    (0, 0x8_0000_0000_0000_0000),
];

fn fpatan_amd_poly(z: Fp68, coefficients: &[(i32, u128); 8]) -> Fp68 {
    coefficients.iter().rev().fold(Fp68::ZERO, |v, &(e, m)| {
        v.mul_rn(z).add_rn(Fp68 { neg: false, e, m })
    })
}

fn fpatan_amd(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
    let (yu, xu) = (unpack(y), unpack(x));
    if yu.class != Class::Finite || xu.class != Class::Finite {
        return ext_fpatan(y, x, cw);
    }
    let ay = Fp68::from_unpacked(&Unpacked { neg: false, ..yu });
    let ax = Fp68::from_unpacked(&Unpacked { neg: false, ..xu });
    let direct = (yu.exp, yu.sig) <= (xu.exp, xu.sig);
    let q = if direct { ay.div_rn(ax) } else { ax.div_rn(ay) };
    let z = q.mul_rn(q);
    let cube = q.mul_rn(z);
    let numerator = cube.mul_rn(fpatan_amd_poly(z, &FPATAN_AMD_P));
    let residual = numerator.div_rn(fpatan_amd_poly(z, &FPATAN_AMD_Q));

    // Only a quadrant adjustment rounds the core angle to 68 bits. In the
    // direct case q - residual is the final operation, including exact ties.
    let (base, term) = if !xu.neg && direct {
        let term = Fp68 {
            neg: true,
            ..residual
        };
        (q, term)
    } else {
        let angle = q.sub_rn(residual);
        let pi = round_big68(Big::pi());
        let base = Fp68 {
            neg: false,
            e: pi.e - i32::from(!direct),
            m: pi.m >> 60,
        };
        // pi - angle for negative x in the direct case, otherwise pi/2
        // plus the angle for negative x or minus it for positive x.
        let term = Fp68 {
            neg: direct || !xu.neg,
            ..angle
        };
        (base, term)
    };
    let (_, e, m) = base.add_guarded(term);
    round_pack(yu.neg, e, m << 57, false, precision_of(cw), rc_of(cw))
}

/// pi rounded to nearest at 66 bits, as an integer times 2^-64: the pi FPTAN reduces by (SDM
/// vol. 1 8.3.8; `X87.FPTAN.INTEL-6-60.VALUE-reduction`).
const PI66: u128 = 0x3_243F_6A88_85A3_08D3;

/// Reduce a finite magnitude below 2^63 by the nearest multiple of pi66/2.
fn reduce_half_pi_66(u: &Unpacked) -> (Big, bool) {
    let (r, quadrant) = reduce_quadrant_66(u);
    (r, quadrant & 1 != 0)
}

/// Return the remainder and the low two bits of the nearest multiple.
fn reduce_quadrant_66(u: &Unpacked) -> (Big, u8) {
    if u.exp < -1 {
        return (Big::from_unpacked(&Unpacked { neg: false, ..*u }), 0);
    }
    // The unrounded integer quotient and remainder stay in range even in the top binade.
    let x = (u.sig as u128) << (u.exp + 2);
    let k = x / PI66;
    let rem = x % PI66;
    if rem > PI66 / 2 {
        (Big::norm(true, 62, PI66 - rem), ((k + 1) & 3) as u8)
    } else {
        (Big::norm(false, 62, rem), (k & 3) as u8)
    }
}

/// Intel sine and cosine corrections in z = d^2. The cubics P and Q apply to a
/// displacement d from a table centre. The quintics H and G apply directly below
/// 1/4. The coefficients have 67 bits. Starting from the minimax polynomials
/// (cos d and sin(d)/d), fix the first coefficient on that grid and recompute
/// the others. See docs/x87-atlas/CLAIMS.md for the rounding intervals used
/// to constrain P and G on INTEL-6-60 (dc-gj1cr.7). Successive
/// midpoints constrain P[2], P[3] and Q[3] on both sides at 67 bits.
const FPTAN_TABLE_P: [Big; 4] = [
    Big { neg: false, e: -2, m: 0xFFFF_FFFF_FFFF_FF45_0000_0000_0000_0000 },
    Big { neg: true, e: -5, m: 0xAAAA_AAAA_AA73_9F5C_C000_0000_0000_0000 },
    Big { neg: false, e: -10, m: 0xB60B_60A1_E636_5CE2_6000_0000_0000_0000 },
    Big { neg: true, e: -16, m: 0xD007_311A_ADC7_7FE2_0000_0000_0000_0000 },
];
const FPTAN_TABLE_Q: [Big; 4] = [
    Big { neg: false, e: -3, m: 0xAAAA_AAAA_AAAA_AA88_A000_0000_0000_0000 },
    Big { neg: true, e: -7, m: 0x8888_8888_8874_7FB6_C000_0000_0000_0000 },
    Big { neg: false, e: -13, m: 0xD00D_00C1_6408_9D35_C000_0000_0000_0000 },
    Big { neg: true, e: -19, m: 0xB8EA_E2DC_C1E6_4248_0000_0000_0000_0000 },
];
// Shared by the split and single-chain evaluations. Their independent
// midpoint bounds pin the final two terms of each series at 67 bits.
const FPTAN_SMALL_H: [Big; 6] = [
    Big { neg: false, e: -2, m: 0xFFFF_FFFF_FFFF_FFFF_C000_0000_0000_0000 },
    Big { neg: true, e: -5, m: 0xAAAA_AAAA_AAAA_A84E_E000_0000_0000_0000 },
    Big { neg: false, e: -10, m: 0xB60B_60B6_0B43_1437_4000_0000_0000_0000 },
    Big { neg: true, e: -16, m: 0xD00D_00CE_B6AB_3E59_E000_0000_0000_0000 },
    Big { neg: false, e: -22, m: 0x93F2_75EC_3EA6_9260_0000_0000_0000_0000 },
    Big { neg: true, e: -29, m: 0x8F49_E490_6A29_835F_0000_0000_0000_0000 },
];
const FPTAN_SMALL_G: [Big; 6] = [
    Big { neg: false, e: -3, m: 0xAAAA_AAAA_AAAA_AAAA_A000_0000_0000_0000 },
    Big { neg: true, e: -7, m: 0x8888_8888_8888_87C6_A000_0000_0000_0000 },
    Big { neg: false, e: -13, m: 0xD00D_00D0_0CEE_78EE_8000_0000_0000_0000 },
    Big { neg: true, e: -19, m: 0xB8EF_1D29_EA12_ADAE_0000_0000_0000_0000 },
    Big { neg: false, e: -26, m: 0xD732_2245_DF40_A65E_0000_0000_0000_0000 },
    Big { neg: true, e: -33, m: 0xB060_7E04_C29A_BC9B_0000_0000_0000_0000 },
];

/// Sine and cosine of r after reduction by pi/2. For |r| >= 1/4 the centre c
/// is |r| cut to three significant bits plus half the last place. The residual
/// sine and the cosine correction enter the four products at 64 bits. The
/// products and the combined corrections each keep 67 bits. Return each final
/// sum and whether it is exact. FSIN and FCOS evaluate the small polynomials
/// in two halves. FSINCOS and FPTAN use one Horner chain per polynomial.
fn sincos_reduced_intel(r: Big, paired: bool) -> ((Big, bool), (Big, bool)) {
    let ar = Big { neg: false, ..r };
    let (s, c) = if ar.is_zero() {
        ((ar, true), (Big::from_u64(1), true))
    } else if ar.e < -2 {
        let z = cut67(ar.mul(ar));
        let (w, p) = if paired {
            (
                cut67(z.mul(intel_poly(z, &FPTAN_SMALL_H))),
                near64(z.mul(intel_poly(z, &FPTAN_SMALL_G))),
            )
        } else {
            // The fourth power uses one truncated 64-bit copy of z. Combine
            // the two products before cutting 1 - cos r or rounding (r - sin r)/r.
            let v = cut67(z.mul(Big { m: z.m >> 64 << 64, ..z }));
            let series = |c: &[Big; 6]| {
                let even = intel_poly(v, &[c[0], c[2], c[4]]);
                let odd = intel_poly(v, &[c[1], c[3], c[5]]);
                big_add_exact(cut67(z.mul(even)), cut67(v.mul(odd))).0
            };
            (cut67(series(&FPTAN_SMALL_H)), near64(series(&FPTAN_SMALL_G)))
        };
        let d = cut67(ar.mul(p));
        (big_add_exact(ar, d.neg()), big_add_exact(Big::from_u64(1), w.neg()))
    } else {
        let centre = Big {
            m: (ar.m >> 125 << 125) | 1 << 124,
            ..ar
        };
        let (sk, ck) = (
            big_round_nearest(big_sin(centre), 67),
            big_round_nearest(big_cos(centre), 67),
        );
        let d = ar.sub(centre);
        let z = cut67(d.mul(d));
        // The two products in d - sin d are cut separately before subtraction.
        let q = intel_poly(z, &FPTAN_TABLE_Q);
        let sd = near64(d.sub(cut67(d.mul(cut67(z.mul(q))))));
        // 1 - cos d
        let w = near64(z.mul(intel_poly(z, &FPTAN_TABLE_P)));
        let ds = cut67(cut67(ck.mul(sd)).sub(cut67(sk.mul(w))));
        let dc = cut67(cut67(sk.mul(sd)).add(cut67(ck.mul(w))));
        (big_add_exact(sk, ds), big_add_exact(ck, dc.neg()))
    };
    ((if r.neg { s.0.neg() } else { s.0 }, s.1), c)
}

/// A subnormal stays as supplied. A pseudo-denormal becomes a normal.
fn tiny_angle_intel(x: &Ext80, u: &Unpacked) -> Ext80 {
    if u.exp < 1 - BIAS { *x } else { pack(u.neg, u.exp, u.sig) }
}

/// FSIN, FCOS and FSINCOS. The signs and the exchange of sine and cosine precede
/// directed rounding.
fn sincos_intel(x: &Ext80, cw: u16, paired: bool) -> (Ext80, Ext80) {
    if let Some(nan) = intel_nan([x]) {
        return (nan, nan);
    }
    let u = unpack(x);
    match u.class {
        Class::Zero => return (*x, ext_one()),
        Class::Inf | Class::Nan => return (indefinite(), indefinite()),
        Class::Finite => {}
    }
    if u.exp >= 63 {
        // Both single instructions leave x in place. FSINCOS pushes nothing.
        return (*x, *x);
    }
    if u.exp < -68 {
        // All roundings give the operand (including a subnormal) and one.
        return (tiny_angle_intel(x, &u), ext_one());
    }
    let (r, k) = reduce_quadrant_66(&u);
    let (s, c) = sincos_reduced_intel(r, paired);
    let (sin, cos) = if k & 1 == 0 { (s, c) } else { (c, s) };
    let rounded = |(v, exact): (Big, bool), negate| {
        round_pack(v.neg ^ negate, v.e, v.m, !exact, 64, rc_of(cw))
    };
    (rounded(sin, u.neg ^ (k >= 2)), rounded(cos, k == 1 || k == 2))
}

/// The Intel FPTAN (measured on INTEL-6-60, docs/x87-atlas/CLAIMS.md, dc-gj1cr.7): `|x|` reduced
/// by pi/2 with the 66-bit pi, exactly (k the nearest integer to `|x| / (pi66/2)`, `r = |x| - k
/// pi66/2`); sin r and cos r from `sincos_reduced_intel` cut to 67 bits; `S / C` for an even k and
/// `-C / S` for an odd one, x's sign, rounded once. The integer reduction covers
/// the last binade below 2^63 as well. At and beyond 2^63 the instruction leaves
/// the finite operand in ST(0) and reports C2.
fn fptan_intel(x: &Ext80, cw: u16) -> Ext80 {
    if let Some(nan) = intel_nan([x]) {
        return nan;
    }
    let u = unpack(x);
    if u.class != Class::Finite {
        return ext_tan(x, cw);
    }
    if u.exp >= 63 {
        return *x;
    }
    if u.exp < -68 {
        // Below 2^-68 the operand itself, with pseudo-denormals normalized.
        return tiny_angle_intel(x, &u);
    }
    let (r, odd) = reduce_half_pi_66(&u);
    let ((s, _), (c, _)) = sincos_reduced_intel(r, true);
    let (s, c) = (cut67(s), cut67(c));
    let (num, den) = if odd { (c.neg(), s) } else { (s, c) };
    let v = num.div(den);
    // Both significands have at most 67 bits. If the denominator's odd part divides
    // the numerator, the quotient terminates within those 67 bits. In particular
    // the two cuts cancel for tiny power-of-two remainders near multiples of pi/2.
    let sticky = !num.m.is_multiple_of(den.m >> den.m.trailing_zeros());
    round_pack(v.neg != u.neg, v.e, v.m, sticky, precision_of(cw), rc_of(cw))
}

/// Common constant term inferred from AMD's tiny-angle rounding cycles.
const FPTAN_AMD_CONSTANT: Fp68 = Fp68 {
    neg: false,
    e: 0,
    m: 0xb_9f25_a5ee_f7c7_9a2c,
};

/// Nonconstant terms of r P(r²) / Q(r²) for |r| <= pi/4. Each tuple is a sign,
/// exponent and 68-bit significand. Direct and reciprocal probes on AMD-23-1
/// distinguish the higher terms with Q's leading coefficient fixed at 2^-19
/// (docs/x87-atlas/CLAIMS.md, dc-gj1cr.7).
const FPTAN_AMD_P: [(bool, i32, u128); 4] = [
    (true, -3, 0xc_c3a3_70aa_4a78_9270),
    (false, -8, 0xb_ae23_c0c0_df90_b4e9),
    (true, -15, 0xa_fa1f_16e6_fb50_0d11),
    (false, -25, 0xb_6a50_3b05_6eb1_3db4),
];
const FPTAN_AMD_Q: [(bool, i32, u128); 4] = [
    (true, -1, 0xa_f057_4ac9_e278_8b64),
    (false, -5, 0xa_36f5_651e_07ee_2670),
    (true, -11, 0x9_978e_ffe4_8a95_ac2f),
    (false, -19, 0x8_0000_0000_0000_0000),
];

fn fptan_amd_poly(z: Fp68, coefficients: &[(bool, i32, u128); 4]) -> Fp68 {
    amd_poly(z, coefficients)
        .mul_rn(z)
        .add_rn(FPTAN_AMD_CONSTANT)
}

/// AMD-23-1 FPTAN reduces the argument by pi66/2. Below 2^-34 in magnitude,
/// both polynomials round to their common constant. The quotient or its
/// negative reciprocal rounds once under the caller's rounding control.
fn fptan_amd(x: &Ext80, cw: u16) -> Ext80 {
    let u = unpack(x);
    if u.class != Class::Finite {
        return ext_tan(x, cw);
    }
    if u.exp >= 63 {
        return *x;
    }
    let (r, odd) = reduce_half_pi_66(&u);
    let arg = Fp68 {
        neg: r.neg ^ u.neg,
        e: r.e,
        m: r.m >> 60,
    };
    let (p, denominator) = if r.e < -34 {
        (FPTAN_AMD_CONSTANT, FPTAN_AMD_CONSTANT)
    } else {
        let z = arg.mul_rn(arg);
        (
            fptan_amd_poly(z, &FPTAN_AMD_P),
            fptan_amd_poly(z, &FPTAN_AMD_Q),
        )
    };
    let numerator = arg.mul_rn(p);
    if odd {
        denominator.div_to_ext(
            Fp68 {
                neg: !numerator.neg,
                ..numerator
            },
            cw,
        )
    } else {
        numerator.div_to_ext(denominator, cw)
    }
}

/// Intel (`Soft-Intel`, `Hybrid-Intel`).
pub(crate) mod intel {
    use super::{Ext80, transcendental_cw};

    /// Intel F2XM1 (dc-gj1cr.4). Below 2^-68 in magnitude the result is the rounded product
    /// with ln 2. Up to 1/4, `f2xm1_cut67` adds a 64-bit correction to the 67-bit product,
    /// evaluating the odd and even powers separately. From 1/4 to 1, `f2xm1_table64` uses
    /// centred intervals of width 1/64 below 1/2 and 1/32 above it.
    pub(crate) fn ext_f2xm1(x: &Ext80, cw: u16) -> Ext80 {
        super::f2xm1_cut67(x, transcendental_cw(cw))
    }

    /// `log2(x)` formed in the processor's steps and cut to 67 bits (`fyl2x_intel_log2`), times
    /// `y` exactly, rounded once (dc-gj1cr.5).
    pub(crate) fn ext_fyl2x(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
        super::fyl2x_intel(y, x, transcendental_cw(cw))
    }

    /// Intel FYL2XP1 shares the logarithm series and the product with FYL2X.
    #[allow(dead_code)] // read by tools/x87-atlas, outside Excel's chains
    pub(crate) fn ext_fyl2xp1(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
        super::fyl2xp1_intel(y, x, transcendental_cw(cw))
    }

    /// The angle of the smaller ratio (through 3/64 the arctangent of the quotient cut to 67 bits,
    /// below 2^-40 that quotient itself, a table of atan(j/32) above 3/64), and outside the
    /// first octant pi/2 or pi with that angle cut to 67 bits (`fpatan_table32`, dc-gj1cr.6).
    pub(crate) fn ext_fpatan(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
        super::fpatan_intel(y, x, transcendental_cw(cw))
    }

    /// The operand reduced by pi/2 with the 66-bit pi, sin r and cos r each cut to 67 bits (from
    /// 1/4 through a table), their quotient rounded once (`fptan_intel`, dc-gj1cr.7).
    pub(crate) fn ext_tan(x: &Ext80, cw: u16) -> Ext80 {
        super::fptan_intel(x, transcendental_cw(cw))
    }

    /// FSINCOS in (sine, cosine) order. When C2 is set the caller uses
    /// just the unchanged operand in the first position.
    #[allow(dead_code)] // read by tools/x87-atlas, outside Excel's chains
    pub(crate) fn ext_sincos(x: &Ext80, cw: u16) -> (Ext80, Ext80) {
        super::sincos_intel(x, cw, true)
    }

    #[allow(dead_code)] // read by tools/x87-atlas
    pub(crate) fn ext_sin(x: &Ext80, cw: u16) -> Ext80 {
        super::sincos_intel(x, cw, false).0
    }

    #[allow(dead_code)] // read by tools/x87-atlas
    pub(crate) fn ext_cos(x: &Ext80, cw: u16) -> Ext80 {
        super::sincos_intel(x, cw, false).1
    }
}

/// AMD (`Soft-AMD`, `Hybrid-AMD`): Excel's reference machine is AMD.
pub(crate) mod amd {
    use super::{Ext80, transcendental_cw};

    /// 68-bit rational `[7/6]` approximation of `tanh(x ln 2 / 2) = x P(x^2) / Q(x^2)`,
    /// reconstructed by one division `(2 u) / (Q(x^2) - u)` rounded once under the
    /// rounding control (dc-gj1cr.4): the shape the x87 atlas's interval probe found on AMD-23-1
    /// (dna-firehorse; identical canary digests to Excel's Ryzen 7 4800H). Exact on every probed
    /// row below 2^-6 and >99.97% on `[-1/2, 1/2]` (`map-exp`, `map-pow2`, `deep`).
    pub(crate) fn ext_f2xm1(x: &Ext80, cw: u16) -> Ext80 {
        super::f2xm1_amd_rat68(x, transcendental_cw(cw))
    }

    /// A split 68-bit logarithm with a rational correction, times y exactly (dc-gj1cr.5).
    pub(crate) fn ext_fyl2x(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
        super::fyl2x_amd(y, x, transcendental_cw(cw))
    }

    /// Round the smaller ratio to 68 bits before taking its arctangent (dc-gj1cr.6).
    pub(crate) fn ext_fpatan(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
        super::fpatan_amd(y, x, transcendental_cw(cw))
    }

    /// The pi66 reduction and 68-bit tangent ratio (dc-gj1cr.7).
    pub(crate) fn ext_tan(x: &Ext80, cw: u16) -> Ext80 {
        super::fptan_amd(x, transcendental_cw(cw))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn ext_bits(x: &Ext80) -> u128 {
        let mut b = [0u8; 16];
        b[..10].copy_from_slice(&x.0);
        u128::from_le_bytes(b)
    }

    /// INTEL-6-60, masked invalid operations. Check both operand orders.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_preserves_the_selected_nan_payload() {
        let cw = CW_PC64_RN;
        let signal = ext_const(0x7fff, 0x8000_0000_0000_0006);
        let quiet = ext_const(0x7fff, 0xc000_0000_0000_0006);
        let smaller = ext_const(0x7fff, 0xc000_0000_0000_0003);
        let unsupported = ext_const(0x7fff, 0);
        assert_eq!(intel::ext_f2xm1(&signal, cw), quiet);
        assert_eq!(intel::ext_sincos(&signal, cw), (quiet, quiet));
        for (a, b, expected) in [
            (smaller, signal, smaller),
            (smaller, quiet, quiet),
            (smaller, ext_chs(&smaller, cw), smaller),
            (smaller, unsupported, indefinite()),
        ] {
            for (y, x) in [(a, b), (b, a)] {
                assert_eq!(intel::ext_fpatan(&y, &x, cw), expected);
                assert_eq!(intel::ext_fyl2x(&y, &x, cw), expected);
                assert_eq!(intel::ext_fyl2xp1(&y, &x, cw), expected);
            }
        }
        let tiny = ext_const(0, 1);
        assert_eq!(intel::ext_fyl2xp1(&tiny, &inf(false), cw), inf(false));
        assert_eq!(intel::ext_fyl2xp1(&inf(false), &ext_chs(&tiny, cw), cw), inf(true));
        assert_eq!(intel::ext_fyl2xp1(&zero(false), &inf(false), cw), indefinite());
    }

    /// INTEL-6-60. At the smallest subnormal, a half-unit ratio, and overflow.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_rounds_at_the_extended_exponent_limits() {
        let least = ext_const(0, 1);
        let negative = pack_raw(true, 0, 3);
        let greatest = ext_const(0x7ffe, u64::MAX);
        let two = ext_from_f64(2.0);
        let four = ext_from_f64(4.0);
        for cw in [0x133f, 0x173f, 0x1b3f] {
            let up = cw == 0x1b3f;
            let down = cw == 0x173f;
            assert_eq!(intel::ext_tan(&negative, cw), negative);
            assert_eq!(intel::ext_f2xm1(&least, cw), if down { zero(false) } else { least });
            assert_eq!(intel::ext_fpatan(&least, &two, cw), if up { least } else { zero(false) });
            assert_eq!(intel::ext_fyl2xp1(&ext_one(), &least, cw), ext_const(0, 1 + u64::from(up)));
            assert_eq!(intel::ext_fyl2x(&least, &two, cw), least);
            assert_eq!(intel::ext_fyl2x(&greatest, &four, cw), if down { greatest } else { inf(false) });
        }
    }

    /// The hardware's transcendental instructions ignore precision control (SDM vol. 1 8.1.5.2,
    /// APM vol. 1 6.2.3.2; measured on INTEL-6-60: 0 of 20,000 operands differ for each), so the
    /// vendor models do. The exact-rounding reference keeps rounding to the field.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vendor_models_ignore_precision_control() {
        let third = ext_div(&ext_one(), &ext_from_f64(3.0), CW_PC64_RN);
        let seven = ext_from_f64(7.0);
        for narrow in [CW_PC53_RN, CW_PC24_RN] {
            assert_eq!(
                intel::ext_f2xm1(&third, narrow),
                intel::ext_f2xm1(&third, CW_PC64_RN)
            );
            assert_eq!(
                amd::ext_f2xm1(&third, narrow),
                amd::ext_f2xm1(&third, CW_PC64_RN)
            );
            assert_eq!(
                intel::ext_fyl2x(&third, &seven, narrow),
                intel::ext_fyl2x(&third, &seven, CW_PC64_RN)
            );
            assert_eq!(
                amd::ext_fyl2x(&third, &seven, narrow),
                amd::ext_fyl2x(&third, &seven, CW_PC64_RN)
            );
            assert_eq!(
                intel::ext_fpatan(&third, &seven, narrow),
                intel::ext_fpatan(&third, &seven, CW_PC64_RN)
            );
            assert_eq!(
                amd::ext_fpatan(&third, &seven, narrow),
                amd::ext_fpatan(&third, &seven, CW_PC64_RN)
            );
            assert_eq!(
                intel::ext_tan(&third, narrow),
                intel::ext_tan(&third, CW_PC64_RN)
            );
            assert_eq!(
                amd::ext_tan(&third, narrow),
                amd::ext_tan(&third, CW_PC64_RN)
            );
            assert_ne!(ext_f2xm1(&third, narrow), ext_f2xm1(&third, CW_PC64_RN));
        }
        // Rounding control is honoured: toward zero is below to nearest here.
        let rz = CW_PC64_RN | 0x0C00;
        assert_ne!(
            amd::ext_f2xm1(&third, rz),
            amd::ext_f2xm1(&third, CW_PC64_RN)
        );
    }

    /// AMD-23-1, CPUID 00800f12, microcode 0x1000065. The atlas's canary probes read both
    /// logarithm paths and the product with ordinary y, FLDLN2 and FLDLG2 (dc-gj1cr.5).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amd_fyl2x_returns_the_measured_amd_results() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for [y, x, rn, rd, ru] in [
            // The polynomial correction rounded RN onto a binary64 midpoint.
            [
                0x3ffe_b172_17f7_d1cf_79ac,
                0x3ffe_b508_48fe_6268_5800,
                0xbffd_b168_a92b_97c7_ebff,
                0xbffd_b168_a92b_97c7_ec00,
                0xbffd_b168_a92b_97c7_ebff,
            ],
            [
                0x3ffd_c35f_5d78_6aca_c0e3,
                0x3ffd_b300_341a_7422_3691,
                0xbffe_941c_17ef_a563_6dc5,
                0xbffe_941c_17ef_a563_6dc6,
                0xbffe_941c_17ef_a563_6dc5,
            ],
            [
                0x3fff_8000_0000_0000_0000,
                0x3ffe_c000_0000_0000_0019,
                0xbffd_d47f_cb8c_0852_f060,
                0xbffd_d47f_cb8c_0852_f061,
                0xbffd_d47f_cb8c_0852_f060,
            ],
            [
                0x3ffe_b172_17f7_d1cf_79ac,
                0x3c01_a184_b16a_bf3e_5000,
                0xc008_b10a_7c31_7207_f3cf,
                0xc008_b10a_7c31_7207_f3cf,
                0xc008_b10a_7c31_7207_f3ce,
            ],
            [
                0x3ff7_ca19_4e56_847b_4290,
                0x3fee_e568_3976_3ded_88a4,
                0xbffb_cc18_f79e_c6d7_39c3,
                0xbffb_cc18_f79e_c6d7_39c4,
                0xbffb_cc18_f79e_c6d7_39c3,
            ],
            [
                0x3ffd_9a20_9a84_fbcf_f799,
                0x3c08_f392_8be4_9d45_5800,
                0xc007_98a2_0d2f_a736_dc87,
                0xc007_98a2_0d2f_a736_dc87,
                0xc007_98a2_0d2f_a736_dc86,
            ],
            [
                0x3ffe_b172_17f7_d1cf_79ac,
                0x4001_c2b6_0b6f_17fd_5800,
                0x3fff_e723_d59d_9c84_6fac,
                0x3fff_e723_d59d_9c84_6fac,
                0x3fff_e723_d59d_9c84_6fad,
            ],
            [
                0x3ffd_9a20_9a84_fbcf_f799,
                0x3db0_9f52_813c_e19e_7000,
                0xc006_b1d0_4c14_5e09_aa1d,
                0xc006_b1d0_4c14_5e09_aa1d,
                0xc006_b1d0_4c14_5e09_aa1c,
            ],
            [
                0xc001_b5be_500f_a92b_2800,
                0x4003_cb6e_a7e8_b23b_4800,
                0xc003_d41c_e9bc_644d_cc1b,
                0xc003_d41c_e9bc_644d_cc1b,
                0xc003_d41c_e9bc_644d_cc1a,
            ],
        ] {
            let (y, x) = (value(y), value(x));
            for (cw, expected) in [(CW_PC64_RN, rn), (0x173f, rd), (0x1b3f, ru)] {
                assert_eq!(amd::ext_fyl2x(&y, &x, cw), value(expected), "{y:?} {x:?}");
            }
        }
    }

    /// `FYL2X(FLDLN2, x)` as LN calls it, on six binary64 operands where the Intel hardware is one
    /// unit below the exact rounding: results read on INTEL-6-60 (dna-koderbot, CPUID 000306c1,
    /// 2026-12-06, `x87-atlas canary --listed`, set `FYL2X/chain-ln`). The Intel model returns the
    /// hardware's bits. The AMD measurements on these operands equal the exact rounding.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fyl2x_returns_the_measured_intel_results() {
        let value = |se: u16, sig: u64| pack_raw(se & 0x8000 != 0, se & 0x7fff, sig);
        // (x, the Intel hardware's result); the exact rounding is one unit larger in magnitude.
        let rows: [((u16, u64), (u16, u64)); 6] = [
            (
                (0x3ee9, 0xa1f0_50bd_9389_2000),
                (0xc006, 0xc075_b0c2_8eb2_c07e),
            ),
            (
                (0x3d20, 0x90a8_b453_9da0_6000),
                (0xc007, 0xfeab_a046_7e6b_03d8),
            ),
            (
                (0x41d9, 0x8cdd_b7be_aca0_5800),
                (0x4007, 0xa452_e2b0_765e_9473),
            ),
            (
                (0x410d, 0xfe2e_a4af_cc51_3800),
                (0x4006, 0xbbd5_f45b_0d28_3067),
            ),
            (
                (0x43cc, 0xb427_2ee4_def9_c800),
                (0x4008, 0xa8b1_88f0_ffc0_0144),
            ),
            (
                (0x4114, 0xd05b_90e5_c52a_9000),
                (0x4006, 0xc07d_2ec6_33a2_2c19),
            ),
        ];
        for ((xe, xs), (re, rs)) in rows {
            let (x, hardware) = (value(xe, xs), value(re, rs));
            let exact = value(re, rs + 1);
            assert_eq!(
                intel::ext_fyl2x(&ext_ln2(), &x, CW_PC64_RN),
                hardware,
                "{x:?}"
            );
            assert_eq!(ext_fyl2x(&ext_ln2(), &x, CW_PC64_RN), exact, "{x:?}");
            assert_eq!(amd::ext_fyl2x(&ext_ln2(), &x, CW_PC64_RN), exact, "{x:?}");
        }
        // From 7/8 to 9/8 (the near-1 path), y = 1: four operands where log2 x cut to 67 bits is
        // one unit off under RN; (x, RN, RD, RU) read on INTEL-6-60 (`x87-atlas intervals` on
        // 400,000 random operands of the band, 2026-12-06, lane x87b).
        let near_one: [[u128; 4]; 4] = [
            [
                0x3fff_8376_49dc_caff_f72a,
                0x3ffa_9db5_0bc2_6976_0f11,
                0x3ffa_9db5_0bc2_6976_0f11,
                0x3ffa_9db5_0bc2_6976_0f12,
            ],
            [
                0x3fff_8f61_d43c_d2ac_efe9,
                0x3ffc_a7a6_a065_ecbe_1c63,
                0x3ffc_a7a6_a065_ecbe_1c63,
                0x3ffc_a7a6_a065_ecbe_1c64,
            ],
            [
                0x3ffe_fde2_aca2_3de6_d968,
                0xbff8_c40d_8279_ffdd_2d12,
                0xbff8_c40d_8279_ffdd_2d13,
                0xbff8_c40d_8279_ffdd_2d12,
            ],
            [
                0x3ffe_e8f2_5465_bf44_8fe4,
                0xbffc_8b69_7911_98c9_010d,
                0xbffc_8b69_7911_98c9_010e,
                0xbffc_8b69_7911_98c9_010d,
            ],
        ];
        let image = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for [x, rn, rd, ru] in near_one {
            let x = image(x);
            let one = ext_one();
            assert_ne!(
                fyl2x_log2_chopped(&one, &x, CW_PC64_RN | 0x0300, 67),
                image(rn),
                "{x:?}"
            );
            assert_eq!(intel::ext_fyl2x(&one, &x, CW_PC64_RN), image(rn), "{x:?}");
            assert_eq!(intel::ext_fyl2x(&one, &x, 0x173f), image(rd), "{x:?}");
            assert_eq!(intel::ext_fyl2x(&one, &x, 0x1b3f), image(ru), "{x:?}");
        }
        // INTEL-6-60, 2026-12-27. Varying y distinguishes adjacent 67-bit
        // logarithms. These expose the fourth power and the two polynomial
        // halves in the series shared with FYL2XP1.
        let near: [[u128; 5]; 4] = [
            [
                0x3fff_b494_10d8_eb5f_6b36,
                0x3fff_88b5_bfb1_26c5_e324,
                0x3ffc_8933_e6ae_60af_6bf1,
                0x3ffc_8933_e6ae_60af_6bf0,
                0x3ffc_8933_e6ae_60af_6bf1,
            ],
            [
                0x3fff_a5cc_eba3_aa34_3763,
                0x3fff_8ed5_8e6c_88fa_4671,
                0x3ffc_d1d5_81fb_2f34_eb1b,
                0x3ffc_d1d5_81fb_2f34_eb1b,
                0x3ffc_d1d5_81fb_2f34_eb1c,
            ],
            [
                0x3fff_8e54_6324_4170_0f7e,
                0x3ffe_e290_37bb_dede_94dd,
                0xbffc_c8a9_460b_514b_f813,
                0xbffc_c8a9_460b_514b_f814,
                0xbffc_c8a9_460b_514b_f813,
            ],
            [
                0x4004_85b6_6a1a_a59c_d991,
                0x3ffe_ea3e_2f93_3bdc_4d6d,
                0xc001_8911_d8ae_6db5_0f0c,
                0xc001_8911_d8ae_6db5_0f0c,
                0xc001_8911_d8ae_6db5_0f0b,
            ],
        ];
        for [y, x, rn, rd, ru] in near {
            let (y, x) = (image(y), image(x));
            assert_eq!(intel::ext_fyl2x(&y, &x, CW_PC64_RN), image(rn), "{y:?} {x:?}");
            assert_eq!(intel::ext_fyl2x(&y, &x, 0x173f), image(rd), "{y:?} {x:?}");
            assert_eq!(intel::ext_fyl2x(&y, &x, 0x1b3f), image(ru), "{y:?} {x:?}");
        }
        // Outside that band, y = 1, and a power of two below 1, whose logarithm the hardware
        // leaves one unit short: (x, RN, RD, RU) read on INTEL-6-207, 2026-12-25 (dc-gj1cr.5).
        let table: [[u128; 4]; 4] = [
            [
                0x3ffe_8000_0000_0000_0000,
                0xbfff_8000_0000_0000_0000,
                0xbfff_8000_0000_0000_0000,
                0xbffe_ffff_ffff_ffff_ffff,
            ],
            [
                0x3ffe_d3ee_66cb_1634_b809,
                0xbffd_8b8b_5664_cc0c_f18c,
                0xbffd_8b8b_5664_cc0c_f18c,
                0xbffd_8b8b_5664_cc0c_f18c,
            ],
            [
                0x3fff_b42b_b0d0_8f6f_5473,
                0x3ffd_fc87_6045_8d2f_8d51,
                0x3ffd_fc87_6045_8d2f_8d51,
                0x3ffd_fc87_6045_8d2f_8d51,
            ],
            [
                0x4000_f17e_8ad0_0a83_0f4f,
                0x3fff_f53a_6bb8_5ee0_ff32,
                0x3fff_f53a_6bb8_5ee0_ff32,
                0x3fff_f53a_6bb8_5ee0_ff33,
            ],
        ];
        for [x, rn, rd, ru] in table {
            let x = image(x);
            let one = ext_one();
            let read = [(0x133f, rn), (0x173f, rd), (0x1b3f, ru)];
            assert!(
                read.iter()
                    .any(|&(cw, r)| fyl2x_log2_chopped(&one, &x, cw, 67) != image(r)),
                "{x:?}"
            );
            for (cw, r) in read {
                assert_eq!(intel::ext_fyl2x(&one, &x, cw), image(r), "{x:?} {cw:x}");
            }
        }
        // Exact cases stay exact: a power of two above 1, and y = 0.
        let eight = ext_from_f64(8.0);
        assert_eq!(
            intel::ext_fyl2x(&ext_ln2(), &eight, CW_PC64_RN),
            ext_fyl2x(&ext_ln2(), &eight, CW_PC64_RN)
        );
        assert_eq!(
            intel::ext_fyl2x(&zero(false), &ext_from_f64(3.0), CW_PC64_RN),
            zero(false)
        );
        // Under Excel's control word the AMD model is today's software x87 on all four.
        let third = ext_div(&ext_one(), &ext_from_f64(3.0), CW_PC64_RN);
        assert_eq!(
            amd::ext_f2xm1(&third, CW_PC64_RN),
            ext_f2xm1(&third, CW_PC64_RN)
        );
        assert_eq!(
            amd::ext_fpatan(&third, &ext_one(), CW_PC64_RN),
            ext_fpatan(&third, &ext_one(), CW_PC64_RN)
        );
        assert_eq!(
            amd::ext_tan(&third, CW_PC64_RN),
            ext_tan(&third, CW_PC64_RN)
        );
    }

    /// Normal FPATAN operands measured on AMD-23-1 (dc-gj1cr.6).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amd_fpatan_returns_the_measured_amd_results() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for (y, x, cw, expected) in [
            (
                0xbfc0_d275_e53f_89ce_067f,
                0x3fff_e58e_b3ec_9d63_55d1,
                0x173f,
                0xbfbf_eab4_0de1_d3e6_9cf6,
            ),
            (
                0x3fff_cc62_7e34_d339_7d2e,
                0x3fc1_e70a_2fef_1040_2a28,
                CW_PC64_RN,
                0x3fff_c90f_daa2_2168_c232,
            ),
            (
                0xbfff_f68c_e960_ab14_050a,
                0xbfca_a15f_d708_1ef7_8030,
                0x1b3f,
                0xbfff_c90f_daa2_2168_c4d2,
            ),
            // An exact core result under upward rounding, and a reciprocal
            // needing the core angle rounded before subtraction from pi/2.
            (
                0x3fff_b3bc_b757_dc57_0f3c,
                0x3fff_e595_efd3_5b8f_ee22,
                0x1b3f,
                0x3ffe_aa09_ccce_64c0_98e1,
            ),
            (
                0x4000_a172_0990_ac3e_62c7,
                0x3fff_d9de_0163_d122_4fc2,
                CW_PC64_RN,
                0x3ffe_fa2b_775e_95ee_fa88,
            ),
        ] {
            assert_eq!(amd::ext_fpatan(&value(y), &value(x), cw), value(expected));
        }
    }

    /// Normal FPTAN operands measured on AMD-23-1 (dc-gj1cr.7).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amd_fptan_returns_the_measured_amd_results() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for (x, cw, expected) in [
            (0x3faf_8400_0000_0000_0000, 0x173f, 0x3faf_83ff_ffff_ffff_ffff),
            (0x3faf_c000_0000_0000_0000, 0x1b3f, 0x3faf_c000_0000_0000_0000),
            (0xbfba_b0fe_e97f_f68b_cf96, 0x1b3f, 0xbfba_b0fe_e97f_f68b_cf95),
            (0x4000_d58e_c21e_dbd7_3e7a, CW_PC64_RN, 0x3ffc_ca82_e9e0_9edd_a4c8),
            // One step down in the magnitude of Q3 changes the directed result.
            (
                0x3ffe_c192_054b_7761_ab0f,
                0x173f,
                0x3ffe_f170_5ab2_465c_8d1c,
            ),
            // One step up in P4 changes this reciprocal at round-to-nearest.
            (
                0x3ffe_d338_fda1_c033_85a6,
                CW_PC64_RN,
                0x3fff_8a96_2018_1e60_9d6a,
            ),
        ] {
            assert_eq!(amd::ext_tan(&value(x), cw), value(expected));
        }
    }

    /// Fourteen review rows from INTEL-6-207 and further probes on INTEL-6-60.
    /// Checked on INTEL-6-60, 2026-12-27.
    /// The multiplier makes a change of one bit in the logarithm visible.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_logarithms_at_inner_midpoints() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for (plus_one, y, x, cw, expected) in [
            (false, 0xbfff_cfb2_8294_89da_f662, 0x3fff_8e26_9f9b_4545_f236, 0x173f, 0xbffc_fb5c_b736_eb97_166c),
            (false, 0xbfff_8e92_cd61_6d9f_1bcd, 0x3ffe_c894_00dd_9f03_818f, CW_PC64_RN, 0x3ffd_c8bb_4fe0_e70f_4c74),
            (false, 0xbfff_8bae_5e03_c784_890c, 0x3fff_9436_e8d4_d0f7_4cdc, CW_PC64_RN, 0xbffc_ec63_5e97_74ba_3cb4),
            (false, 0xbfff_fe10_d27f_e816_ba6b, 0x3fff_9433_bf89_697d_03f7, 0x173f, 0xbffd_d6dc_5e5a_645d_ecf4),
            (false, 0x3fff_82d9_70e3_9f6f_fdf4, 0x3ffe_cc7a_5ed0_1391_3ebc, 0x173f, 0xbffd_a9af_3a95_0c27_d625),
            (true, 0x3fff_bf0e_68ee_390e_f6a4, 0xbffc_a132_c061_491b_9e14, CW_PC64_RN, 0xbffd_bcd9_ed06_655d_bf1f),
            (true, 0x3fff_a904_ab09_9d92_d43b, 0xbffc_bfb3_2413_9e14_3f8f, 0x173f, 0xbffd_ca2c_35f5_9e67_0967),
            (true, 0x3fff_ec6a_44d9_2ed0_e787, 0xbffc_bf93_27d5_0de9_045c, 0x173f, 0xbffe_8d4a_eb06_3539_d4a4),
            (true, 0xbfff_bde6_88f2_f8aa_63eb, 0x3ffd_cd5f_bd8c_520d_9c2c, 0x173f, 0xbffe_b8cd_e0da_d5ef_a4c9),
            (false, 0xbfff_dbe6_08fe_dffa_4335, 0x3ffe_e1ca_12cc_a70f_4fe7, 0x173f, 0x3ffd_9f5a_5860_9725_9087),
            (true, 0xbfff_8872_c417_57d6_1efa, 0xbffb_f541_d661_a034_6bde, 0x173f, 0x3ffc_c8e0_44a3_32f3_e240),
            // A change in the inner Horner sum survives the outer sum and y.
            (false, 0x3ffd_ae71_b89a_1f8d_2716, 0x3fff_9048_5844_4747_8f2c, CW_PC64_RN, 0x3ffa_f116_3722_fa63_c2a2),
            (false, 0x4001_d137_9ac3_9526_8910, 0x3fff_90f5_ae68_3703_add4, CW_PC64_RN, 0x3fff_9639_81fe_ad28_066f),
            (true, 0x3ffd_fc20_65b3_0efe_ecbd, 0x3ffc_be91_a17c_7121_4570, CW_PC64_RN, 0x3ffb_f852_b3ae_155d_9b8c),
            (true, 0x4001_8179_0caf_2c6c_a68a, 0x3ffc_a1d8_8547_e666_05f1, CW_PC64_RN, 0x3ffe_db46_a367_d054_3ba4),
            (false, 0xc001_cba7_aa4a_1250_b8dd, 0x3fff_8eea_0a4f_875d_4798, CW_PC64_RN, 0xbfff_8187_76a4_099e_c343),
            // INTEL-6-60. These distinguish a one-unit change in either direction
            // for each 67-bit coefficient with the other coefficients held fixed.
            (true, 0xbfff_e046_d905_46c6_1652, 0xbffb_ece5_0a1d_cf20_f21a, 0x173f, 0x3ffd_9f19_0202_0e7e_caa8),
            (true, 0xbfff_c592_da2e_1261_6cab, 0xbffb_eda0_1320_e42d_feb4, 0x173f, 0x3ffd_8c9d_7368_0171_9f91),
            (true, 0xbfff_bfe3_e6e3_0d8c_fc32, 0xbffb_fc5a_596a_a91f_ab15, CW_PC64_RN, 0x3ffd_919d_8dbe_f0c9_017a),
            (true, 0x3fff_e54b_fdb5_fc9d_4336, 0xbffb_e835_e80d_88fe_859a, 0x173f, 0xbffd_9f3d_b0a3_a475_e644),
            (true, 0x3fff_d071_4aff_e345_5100, 0xbffb_e1ca_debe_bcf6_bd2c, 0x173f, 0xbffd_8c83_9489_15e9_0afa),
            (true, 0x3fff_b3ff_fcc2_ff0a_6aac, 0xbffb_edcb_344a_65bb_e223, 0x173f, 0xbffd_8034_503c_b2e7_d741),
            (true, 0xbfff_8071_075f_b1b4_1ae0, 0xbffb_f41e_a068_ce70_1fdf, 0x173f, 0x3ffc_bc27_4d4a_acf6_ce8e),
            (true, 0x3fff_dae9_d592_90bf_7afc, 0xbffb_f561_202a_8ae2_ee69, CW_PC64_RN, 0xbffd_a139_aca9_cb0f_c363),
            (true, 0x3fff_df5a_b923_5b6a_b9b9, 0xbffb_f831_896c_5223_2c7f, CW_PC64_RN, 0xbffd_a682_7d1b_6267_04a0),
            (true, 0x3fff_b4f0_0476_626b_b52b, 0x3ffc_c136_2a33_5ddc_fadd, 0x173f, 0x3ffd_b47a_39c9_344b_e30d),
            (true, 0xbfff_a7c4_c040_c322_0152, 0x3ffc_bb11_3976_1177_dc42, CW_PC64_RN, 0xbffd_a271_4424_04e4_f3ff),
            (true, 0x3fff_ab9b_06d2_0499_61e2, 0x3ffc_9ebd_b604_89c4_0ff8, CW_PC64_RN, 0x3ffd_8eb8_4cab_cbcf_d479),
            (true, 0xbfff_f83d_9227_5b73_cf04, 0x3ffc_9d66_7e84_a918_148a, CW_PC64_RN, 0xbffd_ccd4_981c_c558_f474),
            (true, 0x3fff_8976_68e3_c1d3_77f4, 0x3ffc_9d94_39d3_b952_4e4a, 0x173f, 0x3ffc_e316_aa41_b7d3_830a),
            (false, 0xbfff_962e_8def_2129_41eb, 0x3fff_9463_83e9_3590_4fe6, CW_PC64_RN, 0xbffd_8019_061d_f848_e7c5),
        ] {
            let (y, x) = (value(y), value(x));
            let actual = if plus_one {
                intel::ext_fyl2xp1(&y, &x, cw)
            } else {
                intel::ext_fyl2x(&y, &x, cw)
            };
            assert_eq!(actual, value(expected), "{y:?} {x:?} {cw:x}");
        }
    }

    /// INTEL-6-60, seed 808, both endpoints at 1/8 and tiny inputs.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fyl2xp1_keeps_the_input_for_the_first_product() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        let rows: [[u128; 5]; 8] = [
            [
                0xbffb_b985_55be_ff30_dbd6,
                0x3ffd_bae1_3608_12f5_88a8,
                0xbffa_a68f_8dbc_75f6_4150,
                0xbffa_a68f_8dbc_75f6_4151,
                0xbffa_a68f_8dbc_75f6_4150,
            ],
            [
                0xc001_f386_9d39_3bd9_7f2a,
                0x3ffc_bddb_c1e1_66ee_5afe,
                0xbfff_ef07_a220_a6d0_d23a,
                0xbfff_ef07_a220_a6d0_d23b,
                0xbfff_ef07_a220_a6d0_d23a,
            ],
            [
                0xbffb_af08_4305_1ff1_aa02,
                0xbfed_9c97_b32f_4a36_d0b9,
                0x3fea_9a76_911e_eeb1_a349,
                0x3fea_9a76_911e_eeb1_a348,
                0x3fea_9a76_911e_eeb1_a349,
            ],
            [
                0x3ffa_f09b_c3cc_fc03_9f52,
                0xbfc1_986b_5213_e657_f8ef,
                0xbfbd_ceac_771c_428c_28e9,
                0xbfbd_ceac_771c_428c_28e9,
                0xbfbd_ceac_771c_428c_28e8,
            ],
            [
                0x4000_c000_0000_0000_0000,
                0x3ffc_8000_0000_0000_0000,
                0x3ffe_8280_9d5b_e707_2dbe,
                0x3ffe_8280_9d5b_e707_2dbd,
                0x3ffe_8280_9d5b_e707_2dbe,
            ],
            [
                0x4000_c000_0000_0000_0000,
                0xbffc_8000_0000_0000_0000,
                0xbffe_93f3_9040_7e6f_2e66,
                0xbffe_93f3_9040_7e6f_2e67,
                0xbffe_93f3_9040_7e6f_2e66,
            ],
            [
                0x4000_c000_0000_0000_0000,
                0x3fba_8000_0000_0000_0000,
                0x3fbc_8a7f_ac5f_0511_f48d,
                0x3fbc_8a7f_ac5f_0511_f48c,
                0x3fbc_8a7f_ac5f_0511_f48d,
            ],
            [
                0x4000_c000_0000_0000_0000,
                0xbfba_8000_0000_0000_0000,
                0xbfbc_8a7f_ac5f_0511_f48d,
                0xbfbc_8a7f_ac5f_0511_f48d,
                0xbfbc_8a7f_ac5f_0511_f48c,
            ],
        ];
        for [y, x, rn, rd, ru] in rows {
            let (y, x) = (value(y), value(x));
            for (cw, result) in [(0x133f, rn), (0x123f, rn), (0x173f, rd), (0x1b3f, ru)] {
                assert_eq!(intel::ext_fyl2xp1(&y, &x, cw), value(result), "{y:?} {x:?}");
            }
        }
        let y = value(0xbffe_c000_0000_0000_0000);
        assert_eq!(intel::ext_fyl2xp1(&y, &zero(false), CW_PC64_RN), zero(true));
        let outside = value(0xc000_8000_0000_0000_0000);
        assert_eq!(intel::ext_fyl2xp1(&y, &outside, CW_PC64_RN), outside);
    }

    /// INTEL-6-60, seed 805 and the largest operand below 2^63.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fsincos_rounds_both_results_after_reduction() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        let rows: [[u128; 7]; 7] = [
            // Seeds 0x8a271 and 0x8a272. Compare the standalone test below.
            [
                0xbffc_e8f5_ea4e_fa37_7141,
                0xbffc_e6f4_cd97_87f9_f105,
                0xbffc_e6f4_cd97_87f9_f105,
                0xbffc_e6f4_cd97_87f9_f104,
                0x3ffe_f967_5831_2662_f628,
                0x3ffe_f967_5831_2662_f628,
                0x3ffe_f967_5831_2662_f629,
            ],
            [
                0x3ffc_ef2b_562e_9622_a76d,
                0x3ffc_ed00_2c81_d260_44b8,
                0x3ffc_ed00_2c81_d260_44b8,
                0x3ffc_ed00_2c81_d260_44b9,
                0x3ffe_f90c_8cf8_c7c2_5405,
                0x3ffe_f90c_8cf8_c7c2_5405,
                0x3ffe_f90c_8cf8_c7c2_5405,
            ],
            [
                0x3ffb_e1b6_0362_4bd5_7152,
                0x3ffb_e141_1c63_413c_1e11,
                0x3ffb_e141_1c63_413c_1e11,
                0x3ffb_e141_1c63_413c_1e12,
                0x3ffe_fe72_6430_c469_d9de,
                0x3ffe_fe72_6430_c469_d9dd,
                0x3ffe_fe72_6430_c469_d9de,
            ],
            [
                0xbffd_e83b_a660_9f09_11f2,
                0xbffd_e059_f88f_eeaf_dfc3,
                0xbffd_e059_f88f_eeaf_dfc3,
                0xbffd_e059_f88f_eeaf_dfc2,
                0x3ffe_e61d_4502_937f_24ec,
                0x3ffe_e61d_4502_937f_24ec,
                0x3ffe_e61d_4502_937f_24ed,
            ],
            [
                0xc01a_b1e6_1db4_f083_242c,
                0x3ffe_e40f_32fe_e16f_7ad6,
                0x3ffe_e40f_32fe_e16f_7ad6,
                0x3ffe_e40f_32fe_e16f_7ad7,
                0x3ffd_e897_e953_37a1_fc95,
                0x3ffd_e897_e953_37a1_fc95,
                0x3ffd_e897_e953_37a1_fc96,
            ],
            [
                0x403b_faa9_84e4_f825_670f,
                0xbffe_c8cb_0cc5_b55a_50aa,
                0xbffe_c8cb_0cc5_b55a_50aa,
                0xbffe_c8cb_0cc5_b55a_50a9,
                0xbffe_9ecd_561c_30e0_541b,
                0xbffe_9ecd_561c_30e0_541c,
                0xbffe_9ecd_561c_30e0_541b,
            ],
            [
                0x403d_ffff_ffff_ffff_ffff,
                0x3ffe_e0ab_9300_da6d_2684,
                0x3ffe_e0ab_9300_da6d_2684,
                0x3ffe_e0ab_9300_da6d_2685,
                0x3ffd_f56e_c1e0_a37c_4176,
                0x3ffd_f56e_c1e0_a37c_4176,
                0x3ffd_f56e_c1e0_a37c_4177,
            ],
        ];
        for [x, sn, sd, su, cn, cd, cu] in rows {
            let x = value(x);
            for (cw, s, c) in [
                (CW_PC64_RN, sn, cn),
                (0x123f, sn, cn),
                (0x173f, sd, cd),
                (0x1b3f, su, cu),
            ] {
                assert_eq!(intel::ext_sincos(&x, cw), (value(s), value(c)), "{x:?}");
            }
        }
        for x in [zero(true), value(0x3fba_ffff_ffff_ffff_ffff)] {
            for cw in [0x133f, 0x173f, 0x1b3f, 0x1f3f] {
                assert_eq!(intel::ext_sincos(&x, cw), (x, ext_one()));
            }
        }
    }

    /// INTEL-6-60. Separate instructions on inputs from seeds 0x8a271
    /// and 0x8a272. Below 1/4 they can differ from FSINCOS on the same input.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fsin_and_fcos_round_the_two_polynomial_halves() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        let rows: [[u128; 7]; 4] = [
            [
                0xc004_f010_64cd_8f86_d514,
                0x3ffd_a3d9_7a31_06a9_ee56,
                0x3ffd_a3d9_7a31_06a9_ee55,
                0x3ffd_a3d9_7a31_06a9_ee56,
                0xbffe_f289_8b60_b31d_1ab4,
                0xbffe_f289_8b60_b31d_1ab4,
                0xbffe_f289_8b60_b31d_1ab3,
            ],
            [
                0xbffc_e8f5_ea4e_fa37_7141,
                0xbffc_e6f4_cd97_87f9_f105,
                0xbffc_e6f4_cd97_87f9_f106,
                0xbffc_e6f4_cd97_87f9_f105,
                0x3ffe_f967_5831_2662_f628,
                0x3ffe_f967_5831_2662_f628,
                0x3ffe_f967_5831_2662_f629,
            ],
            [
                0xc010_c583_4cf7_ec30_c083,
                0x3ffe_927b_bbb1_c73c_fd9a,
                0x3ffe_927b_bbb1_c73c_fd99,
                0x3ffe_927b_bbb1_c73c_fd9a,
                0xbffe_d1f2_f990_dd29_f504,
                0xbffe_d1f2_f990_dd29_f505,
                0xbffe_d1f2_f990_dd29_f504,
            ],
            [
                0x3ffc_ef2b_562e_9622_a76d,
                0x3ffc_ed00_2c81_d260_44b8,
                0x3ffc_ed00_2c81_d260_44b8,
                0x3ffc_ed00_2c81_d260_44b9,
                0x3ffe_f90c_8cf8_c7c2_5405,
                0x3ffe_f90c_8cf8_c7c2_5404,
                0x3ffe_f90c_8cf8_c7c2_5405,
            ],
        ];
        for [x, sn, sd, su, cn, cd, cu] in rows {
            let x = value(x);
            for (cw, s, c) in [
                (CW_PC64_RN, sn, cn),
                (0x103f, sn, cn),
                (0x173f, sd, cd),
                (0x1b3f, su, cu),
            ] {
                assert_eq!(intel::ext_sin(&x, cw), value(s), "{x:?}");
                assert_eq!(intel::ext_cos(&x, cw), value(c), "{x:?}");
            }
        }
        let limit = value(0x403e_8000_0000_0000_0000);
        assert_eq!(intel::ext_sin(&limit, CW_PC64_RN), limit);
        assert_eq!(intel::ext_cos(&limit, CW_PC64_RN), limit);
    }

    /// `FPTAN` on four operands where the Intel hardware's results are not the exact rounding's.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fptan_returns_the_measured_intel_results() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        // INTEL-6-60, 2026-12-27. Tiny powers of two, directly and after
        // reduction by pi/2. All four control words return the same bits.
        for (x, expected) in [
            (0x3fbb_8000_0000_0000_0000, 0x3fbb_8000_0000_0000_0000),
            (0x3fff_c90f_daa2_2168_c235, 0xc040_8000_0000_0000_0000),
            (0x4000_c90f_daa2_2168_c235, 0x3fbf_8000_0000_0000_0000),
            (0xc001_c90f_daa2_2168_c235, 0xbfc0_8000_0000_0000_0000),
        ] {
            for cw in [0x133f, 0x173f, 0x1b3f, 0x1f3f] {
                assert_eq!(intel::ext_tan(&value(x), cw), value(expected), "{x:x}");
            }
        }
        let last = value(0x403d_ffff_ffff_ffff_ffff);
        for cw in [0x133f, 0x173f, 0x1f3f] {
            assert_eq!(intel::ext_tan(&last, cw), value(0x3fff_ea57_f75b_8bfe_bb70));
        }
        assert_eq!(intel::ext_tan(&last, 0x1b3f), value(0x3fff_ea57_f75b_8bfe_bb71));
        let limit = value(0x403e_8000_0000_0000_0000);
        assert_eq!(intel::ext_tan(&limit, CW_PC64_RN), limit);
        // First six rows from INTEL-6-60, seed 132. The 128-bit evaluation missed
        // these rows below 1/4, in the table and after reduction by pi/2.
        let stages: [[u128; 4]; 8] = [
            [
                0x3ffc_ba3b_a1e8_bda0_fb14,
                0x3ffc_bc50_5234_8c6b_e87c,
                0x3ffc_bc50_5234_8c6b_e87b,
                0x3ffc_bc50_5234_8c6b_e87c,
            ],
            [
                0x3ffc_eb2e_ee84_4d0b_324c,
                0x3ffc_ef68_5f05_0bcf_396e,
                0x3ffc_ef68_5f05_0bcf_396e,
                0x3ffc_ef68_5f05_0bcf_396f,
            ],
            [
                0x3ffe_8035_85a5_f0fe_904e,
                0x3ffe_8c20_01ac_a356_51c8,
                0x3ffe_8c20_01ac_a356_51c7,
                0x3ffe_8c20_01ac_a356_51c8,
            ],
            [
                0x3ffe_9f8a_5f74_a2c3_9c78,
                0x3ffe_b800_9426_d857_b941,
                0x3ffe_b800_9426_d857_b940,
                0x3ffe_b800_9426_d857_b941,
            ],
            [
                0x4012_cefb_44a8_e0e2_210a,
                0xbffc_c01c_7ee1_4df1_d57c,
                0xbffc_c01c_7ee1_4df1_d57d,
                0xbffc_c01c_7ee1_4df1_d57c,
            ],
            [
                0x4014_ce00_89e6_618b_431f,
                0xbffc_b69c_7e06_9b61_1e60,
                0xbffc_b69c_7e06_9b61_1e60,
                0xbffc_b69c_7e06_9b61_1e5f,
            ],
            // Near midpoints in G and P, INTEL-6-60 (seeds 4353 and 3444).
            [
                0x3ffc_97a0_70c1_6f9e_7a8d,
                0x3ffc_98be_a45f_0538_859a,
                0x3ffc_98be_a45f_0538_859a,
                0x3ffc_98be_a45f_0538_859b,
            ],
            [
                0x3ffe_c059_0282_4c87_8ca5,
                0x3ffe_ef23_9343_1c9b_3d90,
                0x3ffe_ef23_9343_1c9b_3d8f,
                0x3ffe_ef23_9343_1c9b_3d90,
            ],
        ];
        for [x, rn, rd, ru] in stages {
            let x = value(x);
            assert_eq!(intel::ext_tan(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_tan(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(intel::ext_tan(&x, 0x1b3f), value(ru), "{x:?}");
        }
        // (x, RN, RD, RU) read on INTEL-6-60 (`x87-atlas intervals` on random operands,
        // 2026-12-06, lane x87b): two near 0.024 where the exact rounding is one unit off under
        // RN, and two below 2^-32 where the hardware returns the operand under RN and one unit
        // less in magnitude toward zero (`X87.FPTAN.INTEL-6-60.RC-tiny`). The Intel model, sin x
        // and cos x each cut to 67 bits and their quotient rounded once (dc-gj1cr.7), returns all.
        let rows: [[u128; 4]; 4] = [
            [
                0x3ff9_c65f_c674_9500_e722,
                0x3ff9_c669_b438_e8cd_bd33,
                0x3ff9_c669_b438_e8cd_bd33,
                0x3ff9_c669_b438_e8cd_bd34,
            ],
            [
                0xbff9_b4e1_a9c1_41ef_835f,
                0xbff9_b4e9_3098_993b_a359,
                0xbff9_b4e9_3098_993b_a35a,
                0xbff9_b4e9_3098_993b_a359,
            ],
            [
                0x3fd7_cc3f_e48f_855c_dff8,
                0x3fd7_cc3f_e48f_855c_dff8,
                0x3fd7_cc3f_e48f_855c_dff7,
                0x3fd7_cc3f_e48f_855c_dff8,
            ],
            [
                0xbfd7_f31c_5e52_6bd7_0d89,
                0xbfd7_f31c_5e52_6bd7_0d89,
                0xbfd7_f31c_5e52_6bd7_0d89,
                0xbfd7_f31c_5e52_6bd7_0d88,
            ],
        ];
        // From 1/4 to pi/4, the table path: four operands (x87-atlas intervals, same day) where the
        // exact rounding is one unit off under RN.
        let table: [[u128; 4]; 4] = [
            [
                0x3ffd_b83f_857e_5fc0_c8b5,
                0x3ffd_c0a2_ded5_ddc7_984f,
                0x3ffd_c0a2_ded5_ddc7_984e,
                0x3ffd_c0a2_ded5_ddc7_984f,
            ],
            [
                0xbffd_929f_61e6_3d53_691f,
                0xbffd_96c4_471b_00a0_fb3d,
                0xbffd_96c4_471b_00a0_fb3e,
                0xbffd_96c4_471b_00a0_fb3d,
            ],
            [
                0x3ffe_9e6c_7906_60c7_9986,
                0x3ffe_b650_54c4_892d_e545,
                0x3ffe_b650_54c4_892d_e544,
                0x3ffe_b650_54c4_892d_e545,
            ],
            [
                0xbffe_b316_b561_1d00_7cdc,
                0xbffe_d76f_863c_a706_affa,
                0xbffe_d76f_863c_a706_affa,
                0xbffe_d76f_863c_a706_aff9,
            ],
        ];
        // In the table path, sin r rounded to 64 bits enters the products and the two
        // corrections are cut to 67 bits: three operands the table form without those two steps
        // misses under RN (same host and day).
        let corrections: [[u128; 4]; 3] = [
            [
                0x3ffd_bb50_96aa_7eeb_d337,
                0x3ffd_c425_1afb_0d6e_2923,
                0x3ffd_c425_1afb_0d6e_2923,
                0x3ffd_c425_1afb_0d6e_2924,
            ],
            [
                0xbffd_e282_b9d1_0744_485d,
                0xbffd_f28b_73ec_a2b1_bb29,
                0xbffd_f28b_73ec_a2b1_bb2a,
                0xbffd_f28b_73ec_a2b1_bb29,
            ],
            [
                0x3ffe_bfe9_823b_2d7e_fa7e,
                0x3ffe_ee53_1bb1_fce8_51aa,
                0x3ffe_ee53_1bb1_fce8_51a9,
                0x3ffe_ee53_1bb1_fce8_51aa,
            ],
        ];
        // Above pi/4 the operand is reduced by pi/2 with the 66-bit pi, exactly, and an odd
        // quotient returns -cos r / sin r with the same cuts: four operands from 1 to 2^12 (an
        // even and an odd quotient with r below 1/4 and in the table; same host and day).
        let reduced: [[u128; 4]; 4] = [
            [
                0x4005_e267_f77f_7dc2_6a4f,
                0x3ffb_d955_98c2_919e_5dbb,
                0x3ffb_d955_98c2_919e_5dba,
                0x3ffb_d955_98c2_919e_5dbb,
            ],
            [
                0xc001_9796_7bc4_f616_7e59,
                0x4004_a1b5_c714_8490_9343,
                0x4004_a1b5_c714_8490_9342,
                0x4004_a1b5_c714_8490_9343,
            ],
            [
                0x4003_e6f6_db47_67e4_2675,
                0x3ffe_adb7_165d_07ca_229c,
                0x3ffe_adb7_165d_07ca_229b,
                0x3ffe_adb7_165d_07ca_229c,
            ],
            [
                0x4003_c230_193f_ba1b_3f96,
                0xbfff_9474_9b3c_c11c_db3d,
                0xbfff_9474_9b3c_c11c_db3e,
                0xbfff_9474_9b3c_c11c_db3d,
            ],
        ];
        // Below 1/4: z = x^2 cut to 67 bits; 1 - cos x as z times (1 - cos x)/z rounded to nearest at 64
        // bits, cut to 67 bits; x - sin x as x times (z times (x - sin x)/(x z) rounded to 64 bits)
        // rounded to 64 bits, cut to 67 bits (lane x87c, INTEL-6-60, 2026-12-06, `intervals`).
        let small: [[u128; 4]; 6] = [
            [
                0xbffa_d0ff_db97_4f63_4961,
                0xbffa_d12e_5709_371d_831a,
                0xbffa_d12e_5709_371d_831b,
                0xbffa_d12e_5709_371d_831a,
            ],
            [
                0x3ffa_da2b_0b9e_8029_348c,
                0x3ffa_da5f_ec1a_db8d_58a6,
                0x3ffa_da5f_ec1a_db8d_58a5,
                0x3ffa_da5f_ec1a_db8d_58a6,
            ],
            [
                0x3ffb_b2bb_b125_2cca_54aa,
                0x3ffb_b330_3632_27a5_6900,
                0x3ffb_b330_3632_27a5_68ff,
                0x3ffb_b330_3632_27a5_6900,
            ],
            [
                0xbffb_c9a6_41bd_f0f8_95e8,
                0xbffb_ca4d_ba18_8b59_94a1,
                0xbffb_ca4d_ba18_8b59_94a2,
                0xbffb_ca4d_ba18_8b59_94a1,
            ],
            [
                0xbffc_f900_351c_da6e_2724,
                0xbffc_fe07_0822_c147_8158,
                0xbffc_fe07_0822_c147_8159,
                0xbffc_fe07_0822_c147_8158,
            ],
            [
                0x3ffc_b07f_449a_f1b3_7c1c,
                0x3ffc_b244_162d_94df_4796,
                0x3ffc_b244_162d_94df_4796,
                0x3ffc_b244_162d_94df_4797,
            ],
        ];
        // In the table path 1 - cos d is z P(z) with P a cubic in z = d^2 (an approximation, not
        // the series) and the four products are cut to 67 bits: four operands from 1/4 to pi/4
        // that the form with the exact 1 - cos d misses (lane x87d, INTEL-6-60, 2026-12-06,
        // `intervals`).
        let polynomial: [[u128; 4]; 4] = [
            [
                0xbffe_8b02_e428_b591_d7a1,
                0xbffe_9a81_1ad5_4ad1_1f30,
                0xbffe_9a81_1ad5_4ad1_1f30,
                0xbffe_9a81_1ad5_4ad1_1f2f,
            ],
            [
                0xbffd_9b55_b1a5_582f_81ca,
                0xbffd_a048_6c0e_25ca_95a6,
                0xbffd_a048_6c0e_25ca_95a7,
                0xbffd_a048_6c0e_25ca_95a6,
            ],
            [
                0x3ffe_c26d_11b9_10b2_d25a,
                0x3ffe_f30f_8d3f_5e0f_5dcc,
                0x3ffe_f30f_8d3f_5e0f_5dcc,
                0x3ffe_f30f_8d3f_5e0f_5dcd,
            ],
            [
                0x3ffd_c9b4_b6cd_5c46_7681,
                0x3ffd_d4d5_0bdf_2339_f9ff,
                0x3ffd_d4d5_0bdf_2339_f9ff,
                0x3ffd_d4d5_0bdf_2339_fa00,
            ],
        ];
        // P and Q started as minimax polynomials on |d| <= 65/1024. W = 1 - cos d enters the
        // products as RN64(z RN64(P(z))) and sin d as RN64(d - d z Q(z)): two operands the fitted
        // cubic misses, and one whose sin d lies 0.0002 of a unit above a rounding midpoint (lane
        // x87d, same host and day).
        let minimax: [[u128; 4]; 3] = [
            [
                0x3ffe_bf8f_a884_8ed5_871f,
                0x3ffe_edab_9999_888c_90b0,
                0x3ffe_edab_9999_888c_90b0,
                0x3ffe_edab_9999_888c_90b1,
            ],
            [
                0xbffd_e6de_f197_6f65_75f0,
                0xbffd_f7e7_bb38_99fd_9e04,
                0xbffd_f7e7_bb38_99fd_9e04,
                0xbffd_f7e7_bb38_99fd_9e03,
            ],
            [
                0xbffe_a763_ce2b_75f4_2400,
                0xbffe_c42d_c98e_cb89_ec42,
                0xbffe_c42d_c98e_cb89_ec43,
                0xbffe_c42d_c98e_cb89_ec42,
            ],
        ];
        // Below 1/4 the two series started as minimax quintics on |x| <= 65/256. Two
        // operands the series miss (lane x87d, same host and day).
        let small_minimax: [[u128; 4]; 2] = [
            [
                0xbffc_9a7f_df07_c753_30b1,
                0xbffc_9bae_c0c2_a8fd_2524,
                0xbffc_9bae_c0c2_a8fd_2525,
                0xbffc_9bae_c0c2_a8fd_2524,
            ],
            [
                0xbffc_fdcb_82fe_fd16_6104,
                0xbffd_818f_b1d9_9315_5fcf,
                0xbffd_818f_b1d9_9315_5fd0,
                0xbffd_818f_b1d9_9315_5fcf,
            ],
        ];
        // The table path's z = d^2 is cut to 67 bits, as below 1/4: three operands from 1/4 to
        // pi/4 where 1 - cos d = z P(z) with the exact square sits just above a rounding midpoint
        // (lane x87e, INTEL-6-60, 2026-12-06, `intervals`).
        let table_z67: [[u128; 4]; 3] = [
            [
                0xbffe_bf30_a71e_1e0c_1d2c,
                0xbffe_ecfa_f1c9_bb1d_78b6,
                0xbffe_ecfa_f1c9_bb1d_78b7,
                0xbffe_ecfa_f1c9_bb1d_78b6,
            ],
            [
                0x3ffe_9fb6_c658_0383_caab,
                0x3ffe_b843_f3bc_f908_836e,
                0x3ffe_b843_f3bc_f908_836e,
                0x3ffe_b843_f3bc_f908_836f,
            ],
            [
                0x3ffe_c0c5_9ca8_ac31_1848,
                0x3ffe_efef_42a4_c3c0_4faf,
                0x3ffe_efef_42a4_c3c0_4fae,
                0x3ffe_efef_42a4_c3c0_4faf,
            ],
        ];
        // Below 2^-68 the operand itself under RN, RD and RU. A pseudo-denormal
        // comes back normalized (lane x87c).
        let tiny: [[u128; 4]; 2] = [
            [
                0x3fba_cbb1_6921_bad1_8806,
                0x3fba_cbb1_6921_bad1_8806,
                0x3fba_cbb1_6921_bad1_8806,
                0x3fba_cbb1_6921_bad1_8806,
            ],
            [
                0x0000_c000_0000_0000_0001,
                0x0001_c000_0000_0000_0001,
                0x0001_c000_0000_0000_0001,
                0x0001_c000_0000_0000_0001,
            ],
        ];
        for [x, rn, rd, ru] in rows
            .into_iter()
            .chain(table)
            .chain(corrections)
            .chain(reduced)
            .chain(small)
            .chain(polynomial)
            .chain(minimax)
            .chain(small_minimax)
            .chain(table_z67)
            .chain(tiny)
        {
            let x = value(x);
            let exact = [ext_tan(&x, CW_PC64_RN), ext_tan(&x, 0x173f), ext_tan(&x, 0x1b3f)];
            assert_ne!(exact, [value(rn), value(rd), value(ru)], "{x:?}");
            assert_eq!(intel::ext_tan(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_tan(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(intel::ext_tan(&x, 0x1b3f), value(ru), "{x:?}");
        }
    }

    /// `FPATAN` on five operand pairs where the Intel hardware's result is not the exact rounding:
    /// four as ATAN calls it (`FPATAN(x, 1)`) and one with another divisor, results under RN, RD
    /// and RU read on INTEL-6-60 (`x87-atlas intervals` on random operands, 2026-12-06, lane
    /// x87b). The Intel model (a table of atan(j/32), dc-gj1cr.6) returns the hardware's bits.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fpatan_returns_the_measured_intel_results() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        const ONE: u128 = 0x3fff_8000_0000_0000_0000;
        // (y, x, RN, RD, RU) as 20 hex digits; the result is atan(y / x).
        let rows: [[u128; 5]; 5] = [
            [
                0x3ffb_acb7_c942_0b43_91dc,
                ONE,
                0x3ffb_ac4f_679f_2dbe_ee23,
                0x3ffb_ac4f_679f_2dbe_ee22,
                0x3ffb_ac4f_679f_2dbe_ee23,
            ],
            [
                0x3ffd_fc64_a0db_f6f8_b1a1,
                ONE,
                0x3ffd_ea7e_7148_cb69_8a7c,
                0x3ffd_ea7e_7148_cb69_8a7c,
                0x3ffd_ea7e_7148_cb69_8a7d,
            ],
            [
                0xbffc_f3a6_3bd6_900e_7475,
                ONE,
                0xbffc_ef33_9105_7e67_16e0,
                0xbffc_ef33_9105_7e67_16e1,
                0xbffc_ef33_9105_7e67_16e0,
            ],
            [
                0xbffe_e5f3_1e85_6f24_0b9e,
                ONE,
                0xbffe_bb5a_0613_a243_b4c8,
                0xbffe_bb5a_0613_a243_b4c8,
                0xbffe_bb5a_0613_a243_b4c7,
            ],
            [
                0xc001_b4a6_4b20_ca40_00f8,
                0x4002_f06c_7542_5fa0_6128,
                0xbffd_b800_12b4_f402_778e,
                0xbffd_b800_12b4_f402_778f,
                0xbffd_b800_12b4_f402_778e,
            ],
        ];
        // |y| > x: pi/2 less the angle of x/|y| cut to 67 bits; as ATAN calls it above 1 (a table
        // ratio and a direct one) and with other divisors (same host and day).
        let above: [[u128; 5]; 4] = [
            [
                0x3fff_c53b_1863_5da3_64b6,
                ONE,
                0x3ffe_fec1_21ca_e5b9_f2a2,
                0x3ffe_fec1_21ca_e5b9_f2a2,
                0x3ffe_fec1_21ca_e5b9_f2a3,
            ],
            [
                0xc003_ad81_89ae_534a_a010,
                ONE,
                0xbfff_c32a_0f29_690e_4e62,
                0xbfff_c32a_0f29_690e_4e63,
                0xbfff_c32a_0f29_690e_4e62,
            ],
            [
                0xbffd_b791_43c1_7892_d977,
                0x3ffd_9d2e_b988_506a_f09f,
                0xbffe_dcd8_5390_5b3b_84f0,
                0xbffe_dcd8_5390_5b3b_84f0,
                0xbffe_dcd8_5390_5b3b_84ef,
            ],
            [
                0x400c_a21c_763a_6d1a_ecb1,
                0x4006_c137_e780_b137_174b,
                0x3fff_c6ad_ad8a_5ce3_a68c,
                0x3fff_c6ad_ad8a_5ce3_a68c,
                0x3fff_c6ad_ad8a_5ce3_a68d,
            ],
        ];
        // Ratios below 3/64: the quotient cut to 67 bits, its arctangent rounded once, and below
        // 2^-40 the cut quotient itself (exact: as ATAN calls it the operand comes back under RD and
        // RU too, `RC-chain-atan`); same host and day.
        let direct: [[u128; 5]; 4] = [
            [
                0x3fce_a0c3_cdd5_7945_f000,
                ONE,
                0x3fce_a0c3_cdd5_7945_f000,
                0x3fce_a0c3_cdd5_7945_f000,
                0x3fce_a0c3_cdd5_7945_f000,
            ],
            [
                0xbfc4_ef95_9720_2264_f7bc,
                0x3ff7_e95d_be18_c99b_9ceb,
                0xbfcc_8369_1e89_97d8_5cd6,
                0xbfcc_8369_1e89_97d8_5cd7,
                0xbfcc_8369_1e89_97d8_5cd6,
            ],
            [
                0x3fda_c2b9_d0a5_b24c_0165,
                0x4000_b803_83d0_2992_fe54,
                0x3fd9_8773_8b72_0396_503b,
                0x3fd9_8773_8b72_0396_503b,
                0x3fd9_8773_8b72_0396_503c,
            ],
            [
                0xbfdb_ff81_19ee_9ac8_9321,
                0x3ffd_b346_9f4f_37ff_837e,
                0xbfdd_b66d_03c4_1826_f0b3,
                0xbfdd_b66d_03c4_1826_f0b4,
                0xbfdd_b66d_03c4_1826_f0b3,
            ],
        ];
        // A negative divisor: pi less the cut angle for |y| <= |x|, pi/2 plus it above (same
        // host and day).
        let negative: [[u128; 5]; 2] = [
            [
                0x4010_ffd7_fef2_e17e_2b25,
                0xc00c_ce20_1562_95c8_233f,
                0x3fff_cf80_78ad_05e6_efad,
                0x3fff_cf80_78ad_05e6_efad,
                0x3fff_cf80_78ad_05e6_efae,
            ],
            [
                0xbfcd_8e87_2c57_c744_086d,
                0xbff8_d291_f7db_2874_3267,
                0xc000_c90f_daa2_2163_57fb,
                0xc000_c90f_daa2_2163_57fc,
                0xc000_c90f_daa2_2163_57fb,
            ],
        ];
        // The table path's arctangent of r: a degree-9 polynomial cut to 67 bits, the denominator
        // cut to 67 bits, the sum T + cut67(atan r) rounded as an exact value (RN = RD = RU on four
        // rows); as ATAN calls it, read on INTEL-6-60 2026-12-06 (lane x87c, `intervals`).
        let polynomial: [[u128; 5]; 6] = [
            [
                0x3ffb_9486_969d_0b18_8000,
                ONE,
                0x3ffb_9444_235b_768d_85cc,
                0x3ffb_9444_235b_768d_85cb,
                0x3ffb_9444_235b_768d_85cc,
            ],
            [
                0xbffb_b55f_69de_dc14_8800,
                ONE,
                0xbffb_b4e6_980b_2862_eb01,
                0xbffb_b4e6_980b_2862_eb01,
                0xbffb_b4e6_980b_2862_eb01,
            ],
            [
                0x3ffc_a890_7eff_b2ec_f000,
                ONE,
                0x3ffc_a710_ef8f_7d56_a123,
                0x3ffc_a710_ef8f_7d56_a123,
                0x3ffc_a710_ef8f_7d56_a123,
            ],
            [
                0xbffe_a3ba_951e_cafb_8800,
                ONE,
                0xbffe_91aa_5124_5d82_8bd8,
                0xbffe_91aa_5124_5d82_8bd8,
                0xbffe_91aa_5124_5d82_8bd8,
            ],
            [
                0xbffd_b7ba_afa4_3f48_8000,
                ONE,
                0xbffd_b066_baa9_ca9e_6d02,
                0xbffd_b066_baa9_ca9e_6d02,
                0xbffd_b066_baa9_ca9e_6d01,
            ],
            [
                0x3ffb_e0b4_2903_8d6e_6000,
                ONE,
                0x3ffb_dfce_fc0d_634b_a29c,
                0x3ffb_dfce_fc0d_634b_a29c,
                0x3ffb_dfce_fc0d_634b_a29c,
            ],
        ];
        // Ratios from 1/64 to 3/64. The direct path subtracts the correction
        // without first cutting the corrected angle to 67 bits (lane x87c).
        let direct_series: [[u128; 5]; 4] = [
            [
                0xbffa_9b45_1fc3_16af_6000,
                ONE,
                0xbffa_9b32_19c7_b872_411e,
                0xbffa_9b32_19c7_b872_411e,
                0xbffa_9b32_19c7_b872_411e,
            ],
            [
                0x3ffa_b64c_810d_2b0a_7000,
                ONE,
                0x3ffa_b62d_b9fc_0918_8030,
                0x3ffa_b62d_b9fc_0918_8030,
                0x3ffa_b62d_b9fc_0918_8031,
            ],
            [
                0x3ffa_912b_53e6_f6da_d000,
                ONE,
                0x3ffa_911b_c76b_e57a_d95a,
                0x3ffa_911b_c76b_e57a_d95a,
                0x3ffa_911b_c76b_e57a_d95b,
            ],
            [
                0x3ffa_8989_58e9_a694_0000,
                ONE,
                0x3ffa_897c_1f98_e478_5286,
                0x3ffa_897c_1f98_e478_5285,
                0x3ffa_897c_1f98_e478_5286,
            ],
        ];
        // INTEL-6-60. Seed 652 on the direct path with unit and non-unit
        // divisors, seed 653 on the table path. The earlier series missed these.
        let stages: [[u128; 5]; 9] = [
            [
                0x3ffa_afcc_9163_a7c2_fe1b,
                0x3fff_8000_0000_0000_0000,
                0x3ffa_afb0_f6d0_3639_0c76,
                0x3ffa_afb0_f6d0_3639_0c75,
                0x3ffa_afb0_f6d0_3639_0c76,
            ],
            [
                0x3ffa_8a9f_416f_4471_102e,
                0x3fff_8000_0000_0000_0000,
                0x3ffa_8a91_b75c_5bd9_6e50,
                0x3ffa_8a91_b75c_5bd9_6e50,
                0x3ffa_8a91_b75c_5bd9_6e50,
            ],
            [
                0x3ffb_b205_ab4d_f9d5_4036,
                0x3fff_f911_8101_b0f3_5ff5,
                0x3ffa_b6da_df42_3993_8764,
                0x3ffa_b6da_df42_3993_8764,
                0x3ffa_b6da_df42_3993_8765,
            ],
            [
                0x3ffb_8fb4_12f5_3789_b3ad,
                0x3fff_d0b9_122d_b1b9_2555,
                0x3ffa_b024_fcdb_860b_3c4e,
                0x3ffa_b024_fcdb_860b_3c4e,
                0x3ffa_b024_fcdb_860b_3c4f,
            ],
            [
                0x3ffc_df07_fd75_bd10_c3b3,
                0x3fff_fe84_ff76_e832_8db1,
                0x3ffb_df70_1180_8112_3659,
                0x3ffb_df70_1180_8112_3658,
                0x3ffb_df70_1180_8112_3659,
            ],
            [
                0x3ffb_f85b_df6f_ef25_8368,
                0x3fff_c07f_2551_fec3_0b69,
                0x3ffb_a4c9_f0f3_63e0_68c7,
                0x3ffb_a4c9_f0f3_63e0_68c7,
                0x3ffb_a4c9_f0f3_63e0_68c7,
            ],
            // INTEL-6-60, seed 0x8c05. At 19/64 choose the lower
            // table centre. Test the direct and reciprocal angles.
            [
                0x3ffd_9800_0000_0000_0000,
                ONE,
                0x3ffd_93c1_b902_bf7a_2df1,
                0x3ffd_93c1_b902_bf7a_2df0,
                0x3ffd_93c1_b902_bf7a_2df1,
            ],
            [
                ONE,
                0x3ffd_9800_0000_0000_0000,
                0x3fff_a41f_6c61_718a_36b9,
                0x3fff_a41f_6c61_718a_36b8,
                0x3fff_a41f_6c61_718a_36b9,
            ],
            // The final bit of the ratio lies beyond bit 128 of the sum.
            [
                ONE,
                0xbfbe_8000_0000_0000_0001,
                0x3fff_c90f_daa2_2168_c235,
                0x3fff_c90f_daa2_2168_c235,
                0x3fff_c90f_daa2_2168_c236,
            ],
        ];
        for [y, x, rn, rd, ru] in stages {
            let (y, x) = (value(y), value(x));
            assert_eq!(intel::ext_fpatan(&y, &x, CW_PC64_RN), value(rn), "{y:?} {x:?}");
            assert_eq!(intel::ext_fpatan(&y, &x, 0x173f), value(rd), "{y:?} {x:?}");
            assert_eq!(intel::ext_fpatan(&y, &x, 0x1b3f), value(ru), "{y:?} {x:?}");
        }
        for [y, x, rn, rd, ru] in rows
            .into_iter()
            .chain(above)
            .chain(direct)
            .chain(negative)
            .chain(polynomial)
            .chain(direct_series)
        {
            let (y, x) = (value(y), value(x));
            let exact = [
                ext_fpatan(&y, &x, CW_PC64_RN),
                ext_fpatan(&y, &x, 0x173f),
                ext_fpatan(&y, &x, 0x1b3f),
            ];
            assert_ne!(exact, [value(rn), value(rd), value(ru)], "{y:?} {x:?}");
            assert_eq!(intel::ext_fpatan(&y, &x, CW_PC64_RN), value(rn), "{y:?} {x:?}");
            assert_eq!(intel::ext_fpatan(&y, &x, 0x173f), value(rd), "{y:?} {x:?}");
            assert_eq!(intel::ext_fpatan(&y, &x, 0x1b3f), value(ru), "{y:?} {x:?}");
        }
    }

    /// INTEL-6-207 review pairs, the odd-series difference and its
    /// sign and quadrant variants. The last six INTEL-6-60 cases
    /// separate both neighbours of each of the three high coefficients.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fpatan_direct_inner_sums() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for (y, x, cw, expected) in [
            (0x3ffb_8be5_fd55_8e8b_1185, 0x3fff_c65c_7766_cc57_862e, 0x133f, 0x3ffa_b46e_bd17_1cfa_8d8c),
            (0x3ffb_8c80_189e_3679_057e, 0x3fff_c2a2_f90b_7d1f_bc43, 0x173f, 0x3ffa_b8ab_c142_7456_be55),
            (0x3ffb_8c80_189e_3679_057e, 0x3fff_c2a2_f90b_7d1f_bc43, 0x1f3f, 0x3ffa_b8ab_c142_7456_be55),
            (0x3ffa_cbdc_9516_4ed2_9b2e, 0x3fff_94b4_68d0_86f0_50d9, 0x173f, 0x3ffa_af5e_b708_e2fd_732e),
            (0x3ffa_cbdc_9516_4ed2_9b2e, 0x3fff_94b4_68d0_86f0_50d9, 0x1f3f, 0x3ffa_af5e_b708_e2fd_732e),
            (0x3ffa_cbdc_9516_4ed2_9b2e, 0x3fff_94b4_68d0_86f0_50d9, 0x1b3f, 0x3ffa_af5e_b708_e2fd_732f),
            (0x3fff_fadd_9174_9aeb_e471, 0x3ffb_b9ed_0d66_c116_7599, 0x133f, 0x3fff_c323_165d_470f_b30f),
            (0x3fff_fadd_9174_9aeb_e471, 0xbffb_b9ed_0d66_c116_7599, 0x173f, 0x3fff_cefc_9ee6_fbc1_d15a),
            (0x3fff_fadd_9174_9aeb_e471, 0xbffb_b9ed_0d66_c116_7599, 0x1f3f, 0x3fff_cefc_9ee6_fbc1_d15a),
            (0xbfff_fadd_9174_9aeb_e471, 0x3ffb_b9ed_0d66_c116_7599, 0x133f, 0xbfff_c323_165d_470f_b30f),
            (0xbfff_fadd_9174_9aeb_e471, 0xbffb_b9ed_0d66_c116_7599, 0x1b3f, 0xbfff_cefc_9ee6_fbc1_d15a),
            (0xbfff_fadd_9174_9aeb_e471, 0xbffb_b9ed_0d66_c116_7599, 0x1f3f, 0xbfff_cefc_9ee6_fbc1_d15a),
            (0x3ffb_b9ed_0d66_c116_7599, 0x3fff_fadd_9174_9aeb_e471, 0x173f, 0x3ffa_bd98_889b_4b21_e4c7),
            (0x3ffb_b9ed_0d66_c116_7599, 0x3fff_fadd_9174_9aeb_e471, 0x1b3f, 0x3ffa_bd98_889b_4b21_e4c8),
            (0x3ffb_b9ed_0d66_c116_7599, 0x3fff_fadd_9174_9aeb_e471, 0x1f3f, 0x3ffa_bd98_889b_4b21_e4c7),
            (0xbffb_b9ed_0d66_c116_7599, 0x3fff_fadd_9174_9aeb_e471, 0x173f, 0xbffa_bd98_889b_4b21_e4c8),
            (0xbffb_b9ed_0d66_c116_7599, 0x3fff_fadd_9174_9aeb_e471, 0x1b3f, 0xbffa_bd98_889b_4b21_e4c7),
            (0xbffb_b9ed_0d66_c116_7599, 0x3fff_fadd_9174_9aeb_e471, 0x1f3f, 0xbffa_bd98_889b_4b21_e4c7),
            (0x3ffa_cf80_fd16_9f28_a78e, 0x3fff_926b_731d_2b0f_ab8e, 0x133f, 0x3ffa_b547_ffa0_a25c_0b67),
            (0x3ffa_beff_d72a_7a21_8b05, 0x3fff_958e_66b6_9f9c_19fd, 0x133f, 0x3ffa_a362_0d9e_a00b_69b7),
            (0x3ffb_b795_4b76_a513_110c, 0x3fff_f5d5_c720_121f_af13, 0x173f, 0x3ffa_bf09_1333_869e_c5f3),
            (0x3ffa_fc08_ebe3_8c9d_8e06, 0x3fff_bb36_84b4_28f2_1efb, 0x173f, 0x3ffa_ac37_d10f_a4fe_a25b),
            (0x3ffa_d1ae_151b_3bb1_abf4, 0x3fff_8fd9_a5d6_889b_b4bb, 0x173f, 0x3ffa_ba72_8ca0_4747_bc06),
            (0x3ffb_8ff4_4530_3e55_ffda, 0x3fff_cafb_f227_3684_39b8, 0x173f, 0x3ffa_b56f_05f8_6b77_97f6),
            // Joint c3 and c5 bounds. Each pair supplies a lower and upper
            // limit on c5 at a proposed c3 change of −20, −19 or −18.
            (0x3ffa_e3ae_0565_893f_377c, 0x3fff_d6a0_ba4c_3ecd_1fa8, 0x173f, 0x3ffa_87bb_f59a_2429_5628),
            (0x3ffa_dc01_f935_2bde_e0ab, 0x3fff_9328_6e8c_b1a0_fe6a, 0x173f, 0x3ffa_bf3a_07c4_974c_a376),
            (0x3ffb_ae18_e13d_e152_b724, 0x3fff_fce4_4450_39ca_8970, 0x173f, 0x3ffa_b020_df6b_3009_d998),
            (0x3ffb_921b_7917_759f_6a82, 0x3fff_c510_b726_6fca_07d2, 0x1b3f, 0x3ffa_bdaa_b0c0_a0f8_465c),
            (0x3ffa_cb37_8ce5_bdd3_3aa9, 0x3fff_87c7_5410_54cf_a272, 0x1b3f, 0x3ffa_bf6f_74f4_3538_5503),
            (0x3ffa_ea9f_b8b0_7cd3_fe7d, 0x3fff_dec7_b97f_51b8_1cb5, 0x173f, 0x3ffa_86c1_9aba_7306_dd1e),
        ] {
            assert_eq!(intel::ext_fpatan(&value(y), &value(x), cw), value(expected), "{y:x} {x:x} {cw:x}");
        }
    }

    /// The first two cases pin the last coefficient from either side.
    /// The other three distinguish rounding the odd sum from cutting it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fpatan_last_table_term() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for (y, x, cw, expected) in [
            (0x3ffc_8cc4_d56a_6978_0cd9, 0x3fff_9d56_da2c_ebd5_d05b, 0x1b3f, 0x3ffb_e417_5cca_4e3e_fed8),
            (0x3ffc_b6b7_71a3_17b4_b6c7, 0x3fff_d08a_8e64_96d4_18c5, 0x1b3f, 0x3ffb_df68_6bbb_2c9c_f66d),
            (0x3ffb_9fb3_656b_caeb_345f, 0x3fff_c56a_708f_06dd_c74e, 0x173f, 0x3ffa_ceea_a9ea_d639_43b5),
            (0x3ffb_8799_2939_1220_c480, 0x3fff_b0d7_a458_917e_41fb, 0x1b3f, 0x3ffa_c424_f22f_f20f_284e),
            (0x3ffb_8e83_c448_ac7d_4c85, 0x3fff_bda7_3a7a_3726_70d8, 0x1b3f, 0x3ffa_c03a_cb15_08d8_b4f6),
        ] {
            assert_eq!(intel::ext_fpatan(&value(y), &value(x), cw), value(expected), "{y:x} {x:x} {cw:x}");
        }
    }

    /// INTEL-6-60. The first pair separates the fourth power and the odd sum.
    /// The remaining pairs distinguish both neighbours of coefficients 1 and 2.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fpatan_table_inner_roundings() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for (y, x, cw, expected) in [
            (0x3ffc_8521_7eb5_8140_2e7d, 0x3fff_93c7_9709_9626_16f4, 0x173f, 0x3ffb_e5a8_0049_272b_67d7),
            (0x3ffc_f6c8_ddeb_1b4d_5153, 0x3fff_dcc7_23a4_38b3_cc2d, 0x133f, 0x3ffc_8e28_54b8_fef0_57fc),
            (0x3ffa_d58a_a21d_2876_97bf, 0x3fff_86f0_9422_8669_5e37, 0x1b3f, 0x3ffa_ca64_fed9_569d_c9b4),
            (0x3ffc_9c3f_046e_2c85_20aa, 0x3fff_8b6a_4ff6_179c_8253, 0x1b3f, 0x3ffc_8e86_7588_0a91_705d),
            (0x3ffb_993c_919e_6ffa_6b7e, 0x3fff_bc5b_60c2_e4d8_ca4b, 0x173f, 0x3ffa_d016_853b_b8a3_1c43),
            (0x3ffa_e9e1_73ad_806e_a48d, 0x3fff_93fe_97b7_f27d_a1da, 0x173f, 0x3ffa_ca1e_54a0_b147_b23e),
        ] {
            assert_eq!(intel::ext_fpatan(&value(y), &value(x), cw), value(expected), "{y:x} {x:x}");
        }
    }

    /// INTEL-6-60. In each pair one input distinguishes the unit
    /// below and the other the unit above the chosen coefficient.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_trig_small_last_terms() {
        let value = |h: u128| pack_raw(false, (h >> 64) as u16, h as u64);
        for (x, cw, expected) in [
            // H[4]
            (0x3ffc_fa33_4e8f_1aa6_827a, 0x173f, 0x3ffe_f865_748e_69a6_9900),
            (0x3ffc_e71c_0d6a_bf28_5da9, 0x133f, 0x3ffe_f981_f595_73b5_8e2b),
            // H[5]
            (0x3ffc_e965_ab50_f07a_d441, 0x173f, 0x3ffe_f961_0990_98e7_a4fb),
            (0x3ffc_f197_03f9_a1a5_8375, 0x173f, 0x3ffe_f8e8_845b_b2d4_35df),
        ] {
            assert_eq!(intel::ext_cos(&value(x), cw), value(expected), "{x:x} {cw:x}");
        }
        for (x, cw, expected) in [
            // G[4]
            (0x3ffc_f2d6_059e_cd7a_f438, 0x133f, 0x3ffc_f090_fb17_7af3_492d),
            (0x3ffc_e7e2_0ee2_d479_353f, 0x133f, 0x3ffc_e5e8_0570_e047_2ba3),
            // G[5]
            (0x3ffc_f6be_8c49_9c36_b951, 0x173f, 0x3ffc_f45d_0dd2_1f6f_d040),
            (0x3ffc_f175_3541_88ef_799c, 0x173f, 0x3ffc_ef39_fc4a_e5b4_6a7e),
        ] {
            assert_eq!(intel::ext_sin(&value(x), cw), value(expected), "{x:x} {cw:x}");
        }
    }

    /// INTEL-6-60. Single instructions use split sums, paired
    /// instructions evaluate the same coefficients in one chain.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_trig_small_inner_sums() {
        let value = |h: u128| pack_raw(false, (h >> 64) as u16, h as u64);
        let x = value(0x3ffc_f54e_9a63_8432_7c0e);
        assert_eq!(intel::ext_tan(&x, 0x173f), value(0x3ffc_fa1c_20a1_8c0a_b3e5));
        let x = value(0x3ffc_eb30_a7d1_ed82_751d);
        assert_eq!(intel::ext_sin(&x, 0x133f), value(0x3ffc_e920_b256_4d52_b1d7));
        let x = value(0x3ffc_de9d_2c85_ee06_6407);
        assert_eq!(intel::ext_cos(&x, 0x173f), value(0x3ffe_f9f9_6f27_5f55_bdde));
        let x = value(0x3ffc_ebbc_f445_f6b0_618a);
        let s = value(0x3ffc_e9a9_4d6d_6745_e69d);
        let c = value(0x3ffe_f93f_0465_f0b6_3e13);
        assert_eq!(intel::ext_sincos(&x, 0x133f), (s, c));
        // A fit to just the paired instructions lost this FSIN case.
        let x = value(0x3ffc_d4d3_2801_d23c_e447);
        assert_eq!(intel::ext_sin(&x, 0x173f), value(0x3ffc_d34b_c257_2d3f_9eec));
    }

    /// INTEL-6-60. Rounding the fourth power in the direct series
    /// moves the result in opposite directions on these inputs.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_fpatan_direct_fourth_power() {
        let value = |h: u128| pack_raw(false, (h >> 64) as u16, h as u64);
        for (y, x, cw, expected) in [
            (0x3ffb_92f4_82c4_9080_0b69, 0x3fff_ddd1_9343_8a05_2164, 0x173f, 0x3ffa_a980_e3dd_24e3_3dbf),
            (0x3ffa_ae86_2acc_4c7e_d10d, 0x3fff_93a8_80fe_24da_41c6, 0x173f, 0x3ffa_9738_6b64_c689_4b9d),
            (0x3ffa_9769_c196_3fd4_978a, 0x3fff_8132_83cf_0fca_651e, 0x173f, 0x3ffa_95f1_612f_2d31_98dc),
        ] {
            assert_eq!(intel::ext_fpatan(&value(y), &value(x), cw), value(expected));
        }
    }

    /// INTEL-6-60. The sine correction must survive three Horner
    /// midpoints and the final rounding of the displacement's sine.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_table_sine_final_term() {
        let value = |h: u128| pack_raw(false, (h >> 64) as u16, h as u64);
        let x = value(0x3ffe_9ef0_66da_c0d1_0749);
        assert_eq!(intel::ext_tan(&x, 0x133f), value(0x3ffe_b717_750a_612c_57ed));
        for (x, cw, s, c) in [
            (0x3ffe_9f1e_bd61_61b0_40c7, 0x133f, 0x3ffe_9512_07ee_d9eb_617a, 0x3ffe_d01e_c391_7e26_1576),
            (0x3ffe_9fa5_1020_0422_ffd1, 0x173f, 0x3ffe_957f_26c3_d8ba_3cc1, 0x3ffe_cfd0_6f50_0e3e_ef19),
        ] {
            assert_eq!(intel::ext_sin(&value(x), cw), value(s));
            assert_eq!(intel::ext_sincos(&value(x), cw), (value(s), value(c)));
        }
    }

    /// INTEL-6-60. Opposite displacements from one centre expose
    /// P[3] through the quotient or sine. The final pair of inputs
    /// distinguishes both one-unit neighbours of its magnitude.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_table_cosine_final_term() {
        let value = |neg, h: u128| pack_raw(neg, (h >> 64) as u16, h as u64);
        for neg in [false, true] {
            let x = value(neg, 0x3ffe_be8c_2729_4b7f_80c8);
            assert_eq!(intel::ext_tan(&x, 0x133f), value(neg, 0x3ffe_ebca_3007_9d38_93d9));
            let x = value(neg, 0x3ffe_a173_d8d6_b480_7f38);
            let cw = if neg { 0x173f } else { 0x1b3f };
            let s = value(neg, 0x3ffe_96f5_dec9_35d6_fa78);
            let c = value(false, 0x3ffe_cec0_dba5_2b4d_5643 - u128::from(neg));
            assert_eq!(intel::ext_sin(&x, cw), s);
            assert_eq!(intel::ext_sincos(&x, cw), (s, c));
        }
        for (x, expected) in [
            (0x3ffe_c167_6462_f231_9f5c, 0x3ffe_f11f_dba6_a29b_03fa),
            (0x3ffe_bd68_94b6_b449_7cbb, 0x3ffe_e9b1_7587_b177_60e4),
        ] {
            assert_eq!(intel::ext_tan(&value(false, x), 0x133f), value(false, expected));
        }
    }

    /// INTEL-6-60. Two successive cosine correction midpoints in the
    /// table path, observable in the quotient and the individual results.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_trig_table_cosine_crossings() {
        let value = |h: u128| pack_raw(false, (h >> 64) as u16, h as u64);
        let x = value(0x3ffe_9ab3_5475_c311_4a0a);
        let c = value(0x3ffe_d2a9_9e6e_f5b9_557c);
        let s = value(0x3ffe_9174_9696_93a7_7d95);
        assert_eq!(intel::ext_tan(&x, 0x133f), value(0x3ffe_b0c2_6772_35e6_575d));
        assert_eq!(intel::ext_cos(&x, 0x133f), c);
        assert_eq!(intel::ext_sincos(&x, 0x133f), (s, c));
        let x = value(0x3ffe_83a1_2c56_e2f2_d803);
        assert_eq!(intel::ext_sin(&x, 0x173f), value(0x3ffd_fbcf_bf04_f83f_c706));
        let x = value(0x3ffe_b9ec_8708_61dd_6109);
        assert_eq!(intel::ext_tan(&x, 0x1b3f), value(0x3ffe_e362_0318_8310_5cb5));
    }

    /// INTEL-6-60, simultaneous crossings in the small even and odd series.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_f2xm1_small_inner_sums() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for (x, cw, expected) in [
            (0x3ffc_eaf6_44eb_8128_14cc, 0x1b3f, 0x3ffc_b087_8965_ffab_ee5d),
            (0xbffc_e085_e3c0_017e_66dd, 0x1b3f, 0xbffc_9060_dd9c_c5a5_7511),
            (0x3ffc_a67c_c951_1bb6_736c, 0x173f, 0x3ffb_f44e_ef1e_6c81_4959),
            (0x3ffc_faa3_f6be_b59c_9f6d, 0x133f, 0x3ffc_bd56_987d_35bc_170b),
            (0x3ffc_ad82_e31e_9ee3_fcc4, 0x133f, 0x3ffb_ff3b_a183_50e2_9949),
            // Crossing all four even sums isolates the twelfth power.
            (0x3ffc_e2a8_7227_7f61_dcab, 0x133f, 0x3ffc_a9cc_da71_d864_3db0),
            (0x3ffc_f9c5_a981_3148_5a97, 0x133f, 0x3ffc_bca0_1210_6f61_dae4),
            (0xbffc_e8f5_da2c_952b_58ff, 0x133f, 0xbffc_9563_476f_0dcc_e7d4),
            (0xbffc_eb4a_29f1_09aa_26e7, 0x133f, 0xbffc_96c4_0875_06b3_5197),
        ] {
            assert_eq!(intel::ext_f2xm1(&value(x), cw), value(expected), "{x:020x} {cw:04x}");
        }
    }

    /// INTEL-6-60. Adjacent choices at the two Horner sums and the later
    /// additions expose both sides of each 67-bit table coefficient.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_f2xm1_table_midpoints() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        for (x, cw, result) in [
            (0x3ffe_f70f_c4f8_5ac6_5616, 0x133f, 0x3ffe_f3c1_eab5_dbff_4ce7),
            (0xbffe_e7f1_fde0_1b4c_df08, 0x173f, 0xbffd_eec5_8631_f55f_4947),
            (0xbffe_9161_2a7a_6813_1f19, 0x1f3f, 0xbffd_a69a_6809_2d68_6173),
            (0x3ffe_9fd9_e91e_448a_0bb9, 0x173f, 0x3ffe_8aa5_9ebe_fbff_1464),
            (0x3ffe_e79a_aaf7_75a0_5b27, 0x1b3f, 0x3ffe_df45_e1f2_92e7_fbec),
            // Odd terms, including the two bounds on the last coefficient.
            (0x3ffe_8762_7c35_8f43_4c77, 0x173f, 0x3ffd_e2b3_6dd5_a22d_ab85),
            (0x3ffe_f935_b5b7_8957_18e4, 0x133f, 0x3ffe_f6ac_3c32_11b1_2443),
            (0x3ffe_dfb7_5fab_a40b_c059, 0x173f, 0x3ffe_d525_439e_9a69_dcc9),
            (0x3ffe_d7e6_14da_20c1_5ac2, 0x133f, 0x3ffe_cb51_d0d5_0155_8e9c),
        ] {
            assert_eq!(intel::ext_f2xm1(&value(x), cw), value(result), "{x:020x} {cw:04x}");
        }
    }

    /// `F2XM1` on ten operands where the Intel hardware's result is not the exact rounding:
    /// results under RN, RD and RU read on INTEL-6-60 (dna-koderbot, CPUID 000306c1, 2026-12-06,
    /// `x87-atlas deep --only F2XM1 --rows`, walks 13, 20, 21, 26, 27). The Intel model (x ln 2
    /// cut to 67 bits, dc-gj1cr.4) returns the hardware's bits under all three.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn intel_f2xm1_returns_the_measured_intel_results() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        // Both endpoints are powers of two minus one. The two neighbours
        // just outside the documented interval come back unchanged.
        for (x, result) in [
            (0x3fff_8000_0000_0000_0000, 0x3fff_8000_0000_0000_0000),
            (0xbfff_8000_0000_0000_0000, 0xbffe_8000_0000_0000_0000),
            (0x3fff_8000_0000_0000_0001, 0x3fff_8000_0000_0000_0001),
            (0xbfff_8000_0000_0000_0001, 0xbfff_8000_0000_0000_0001),
        ] {
            for cw in [0x133f, 0x173f, 0x1b3f, 0x1f3f] {
                assert_eq!(intel::ext_f2xm1(&value(x), cw), value(result));
            }
        }
        // (x, RN, RD, RU) as 20 hex digits.
        let rows: [[u128; 4]; 10] = [
            [
                0x3ff3_80be_d136_0810_2e94,
                0x3ff2_b27e_82df_1066_ea73,
                0x3ff2_b27e_82df_1066_ea73,
                0x3ff2_b27e_82df_1066_ea74,
            ],
            [
                0x3ff3_80be_d136_0810_2e99,
                0x3ff2_b27e_82df_1066_ea7a,
                0x3ff2_b27e_82df_1066_ea7a,
                0x3ff2_b27e_82df_1066_ea7b,
            ],
            [
                0x3ff0_8c48_8932_2bf0_e639,
                0x3fef_c279_ec52_a29e_324a,
                0x3fef_c279_ec52_a29e_324a,
                0x3fef_c279_ec52_a29e_324b,
            ],
            [
                0x3ff0_8c48_8932_2bf0_e646,
                0x3fef_c279_ec52_a29e_325c,
                0x3fef_c279_ec52_a29e_325c,
                0x3fef_c279_ec52_a29e_325d,
            ],
            [
                0xbff3_8e73_8833_108a_03a1,
                0xbff2_c575_f94b_0e8d_d4e2,
                0xbff2_c575_f94b_0e8d_d4e3,
                0xbff2_c575_f94b_0e8d_d4e2,
            ],
            [
                0xbff3_8e73_8833_108a_03a6,
                0xbff2_c575_f94b_0e8d_d4e9,
                0xbff2_c575_f94b_0e8d_d4ea,
                0xbff2_c575_f94b_0e8d_d4e9,
            ],
            [
                0xbff0_81a1_5721_8181_4e94,
                0xbfef_b3b4_284e_012e_5247,
                0xbfef_b3b4_284e_012e_5248,
                0xbfef_b3b4_284e_012e_5247,
            ],
            [
                0xbff0_81a1_5721_8181_4ea1,
                0xbfef_b3b4_284e_012e_5259,
                0xbfef_b3b4_284e_012e_525a,
                0xbfef_b3b4_284e_012e_5259,
            ],
            [
                0xbff7_8cc5_50fe_a3ee_4418,
                0xbff6_c2dc_0546_4036_4184,
                0xbff6_c2dc_0546_4036_4185,
                0xbff6_c2dc_0546_4036_4184,
            ],
            [
                0xbff7_8cc5_50fe_a3ee_4420,
                0xbff6_c2dc_0546_4036_418f,
                0xbff6_c2dc_0546_4036_4190,
                0xbff6_c2dc_0546_4036_418f,
            ],
        ];
        for [x, rn, rd, ru] in rows {
            let x = value(x);
            assert_ne!(ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x1b3f), value(ru), "{x:?}");
        }
        // The old 68-bit factor missed RD, RN, RU and RN respectively. Recorded on
        // INTEL-6-207 and repeated on INTEL-6-60, seed 20261227, one-based input rows
        // 1242, 1806, 12730 and 10582. Row 12730 has no difference between RD and RU.
        let series: [[u128; 4]; 7] = [
            [
                0x3ffa_bb95_26ce_c261_c47e,
                0x3ffa_841b_aad8_9c72_b27b,
                0x3ffa_841b_aad8_9c72_b27a,
                0x3ffa_841b_aad8_9c72_b27b,
            ],
            [
                0x3ff8_ba44_807a_79a5_13f6,
                0x3ff8_819e_f3be_fe2f_024d,
                0x3ff8_819e_f3be_fe2f_024c,
                0x3ff8_819e_f3be_fe2f_024d,
            ],
            [
                0x3ffb_b538_8533_0e6f_9ded,
                0x3ffb_818b_7a7a_5db6_b5d4,
                0x3ffb_818b_7a7a_5db6_b5d4,
                0x3ffb_818b_7a7a_5db6_b5d4,
            ],
            [
                0xbffa_bb26_d60d_bd5e_eb0b,
                0xbff9_ff61_c606_a675_4c0d,
                0xbff9_ff61_c606_a675_4c0d,
                0xbff9_ff61_c606_a675_4c0c,
            ],
            // Near Horner rounding midpoints on INTEL-6-60. Seed 0x4a273,
            // then 0x4a27b. The initial 67-bit coefficients missed these.
            [
                0xbffc_aa24_56d1_3b9f_542e,
                0xbffb_deca_8ffd_5f05_0cc5,
                0xbffb_deca_8ffd_5f05_0cc5,
                0xbffb_deca_8ffd_5f05_0cc4,
            ],
            [
                0xbffc_d989_91e3_602c_a1c8,
                0xbffc_8c35_8c3c_fcbf_707d,
                0xbffc_8c35_8c3c_fcbf_707d,
                0xbffc_8c35_8c3c_fcbf_707c,
            ],
            [
                0x3ffc_fa0b_1179_92a3_2e76,
                0x3ffc_bcd9_0bd9_3ed7_ec50,
                0x3ffc_bcd9_0bd9_3ed7_ec50,
                0x3ffc_bcd9_0bd9_3ed7_ec50,
            ],
        ];
        // The two centred tables. First four rows from the same recording (247,
        // 895, 1068, 1316). Last two from INTEL-6-60, seed 343, near midpoints
        // of the odd correction where a relative-error polynomial differs.
        let corrections: [[u128; 4]; 6] = [
            [
                0x3ffd_b9a7_e9d3_d89c_f1ec,
                0x3ffd_924d_b67f_c7c9_dada,
                0x3ffd_924d_b67f_c7c9_dad9,
                0x3ffd_924d_b67f_c7c9_dada,
            ],
            [
                0xbffd_8f07_3c2c_e3fc_e9c3,
                0xbffc_b443_928a_9846_2106,
                0xbffc_b443_928a_9846_2107,
                0xbffc_b443_928a_9846_2106,
            ],
            [
                0xbffe_c804_a762_eec0_ec4d,
                0xbffd_d619_e1aa_cf75_d3dc,
                0xbffd_d619_e1aa_cf75_d3dd,
                0xbffd_d619_e1aa_cf75_d3dc,
            ],
            [
                0x3ffe_88d7_bbc2_7ad7_f85f,
                0x3ffd_e59f_7147_0a4b_0d2a,
                0x3ffd_e59f_7147_0a4b_0d29,
                0x3ffd_e59f_7147_0a4b_0d2a,
            ],
            [
                0xbffe_b001_5308_d4e6_594c,
                0xbffd_c216_bf14_c2f2_26ad,
                0xbffd_c216_bf14_c2f2_26ae,
                0xbffd_c216_bf14_c2f2_26ad,
            ],
            [
                0x3ffe_ba32_0ead_76f7_ce58,
                0x3ffe_a7d3_4ed2_03d9_832d,
                0x3ffe_a7d3_4ed2_03d9_832c,
                0x3ffe_a7d3_4ed2_03d9_832d,
            ],
        ];
        for [x, rn, rd, ru] in series.into_iter().chain(corrections) {
            let x = value(x);
            assert_eq!(intel::ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x1b3f), value(ru), "{x:?}");
        }
        // Below 2^-68 the hardware returns x ln 2 rounded once, without the cut: two operands
        // near -2^-80 where the cut gives one unit less in magnitude (same host and day,
        // `x87-atlas intervals` on 400 random operands per binade from 2^-80 to 2^-16).
        let tiny: [[u128; 4]; 2] = [
            [
                0xbfaf_a217_bead_dbc4_96cb,
                0xbfae_e0b5_512c_5484_4669,
                0xbfae_e0b5_512c_5484_4669,
                0xbfae_e0b5_512c_5484_4668,
            ],
            [
                0xbfaf_dc90_a958_7403_e430,
                0xbfaf_98e2_5228_1529_8d54,
                0xbfaf_98e2_5228_1529_8d54,
                0xbfaf_98e2_5228_1529_8d53,
            ],
        ];
        for [x, rn, rd, ru] in tiny {
            let x = value(x);
            assert_eq!(intel::ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x1b3f), value(ru), "{x:?}");
        }
        // The higher-order terms give one 64-bit correction to the cut product. Four
        // operands near 0.14 and -0.13 where e^t - 1 of the cut t
        // is one unit off under at least one control word (deep walks 2 and 3, same host and day);
        // on three of them RD equals RU, so the internal value is that 64-bit result.
        let higher: [[u128; 4]; 4] = [
            [
                0x3ffc_8f17_d444_fd20_71e5,
                0x3ffb_d04b_4251_b77d_e02e,
                0x3ffb_d04b_4251_b77d_e02d,
                0x3ffb_d04b_4251_b77d_e02e,
            ],
            [
                0x3ffc_8f17_d444_fd20_71e6,
                0x3ffb_d04b_4251_b77d_e02f,
                0x3ffb_d04b_4251_b77d_e02f,
                0x3ffb_d04b_4251_b77d_e02f,
            ],
            [
                0xbffc_84e8_20f4_1d8f_d15a,
                0xbffb_b033_f927_1c46_ebd4,
                0xbffb_b033_f927_1c46_ebd4,
                0xbffb_b033_f927_1c46_ebd4,
            ],
            [
                0xbffc_84e8_20f4_1d8f_d15e,
                0xbffb_b033_f927_1c46_ebd9,
                0xbffb_b033_f927_1c46_ebd9,
                0xbffb_b033_f927_1c46_ebd9,
            ],
        ];
        for [x, rn, rd, ru] in higher {
            let x = value(x);
            assert_eq!(intel::ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x1b3f), value(ru), "{x:?}");
        }
        // Four operands where the earlier approximation with a 67-bit factor missed
        // (holdout operands 0x87e1c001, same host, 2026-12-06, lane x87e).
        let small_operand: [[u128; 4]; 4] = [
            [
                0x3ffc_9f11_0133_96f4_c936,
                0x3ffb_e8d2_7f36_6253_6a5e,
                0x3ffb_e8d2_7f36_6253_6a5e,
                0x3ffb_e8d2_7f36_6253_6a5f,
            ],
            [
                0xbffc_cd3c_d645_ddc0_4da2,
                0xbffc_84d1_fd0b_535d_84d0,
                0xbffc_84d1_fd0b_535d_84d1,
                0xbffc_84d1_fd0b_535d_84d0,
            ],
            [
                0x3ffb_db06_8ad3_b135_8cb3,
                0x3ffb_9d95_ed4f_2233_212a,
                0x3ffb_9d95_ed4f_2233_212a,
                0x3ffb_9d95_ed4f_2233_212b,
            ],
            [
                0xbffc_fc31_a14d_a882_8c75,
                0xbffc_a0b3_644c_e66f_da8c,
                0xbffc_a0b3_644c_e66f_da8d,
                0xbffc_a0b3_644c_e66f_da8c,
            ],
        ];
        for [x, rn, rd, ru] in small_operand {
            let x = value(x);
            assert_ne!(ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x1b3f), value(ru), "{x:?}");
        }
        // From 1/4 to 1/2 in magnitude, the 1/64 table centred at (2j + 1)/128: four operands
        // (j = 16 and 30 above zero, 18 and 28 below) where the exact rounding is one unit off
        // under RN (x87-atlas intervals on 100,000 random operands of that binade, same host,
        // 2026-12-06, lane x87b).
        let table: [[u128; 4]; 4] = [
            [
                0x3ffd_856b_8258_0509_12c5,
                0x3ffc_cab7_5b9e_04e9_fdbc,
                0x3ffc_cab7_5b9e_04e9_fdbb,
                0x3ffc_cab7_5b9e_04e9_fdbc,
            ],
            [
                0x3ffd_f55e_53e2_af41_83bb,
                0x3ffd_c9ba_f776_4422_0878,
                0x3ffd_c9ba_f776_4422_0877,
                0x3ffd_c9ba_f776_4422_0878,
            ],
            [
                0xbffd_9636_74ec_568d_b658,
                0xbffc_bc6e_3e7f_825d_72a8,
                0xbffc_bc6e_3e7f_825d_72a8,
                0xbffc_bc6e_3e7f_825d_72a7,
            ],
            [
                0xbffd_e627_1134_be60_6b84,
                0xbffd_8911_89dd_c777_1af9,
                0xbffd_8911_89dd_c777_1af9,
                0xbffd_8911_89dd_c777_1af8,
            ],
        ];
        // From 1/2 to 1 the same form with a 1/32 table centred at (2j + 1)/64: four operands
        // where the exact rounding is one unit off under RN (x87-atlas intervals on 100,000
        // random operands of that binade, same host, 2026-12-06, lane x87e).
        let half: [[u128; 4]; 4] = [
            [
                0x3ffe_8b88_c093_e6ee_db63,
                0x3ffd_eb0c_0fb9_2886_af7e,
                0x3ffd_eb0c_0fb9_2886_af7d,
                0x3ffd_eb0c_0fb9_2886_af7e,
            ],
            [
                0x3ffe_a9bd_5f00_5d08_e8fd,
                0x3ffe_955b_2552_c635_6c3e,
                0x3ffe_955b_2552_c635_6c3e,
                0x3ffe_955b_2552_c635_6c3f,
            ],
            [
                0xbffe_f042_f78b_e908_b90e,
                0xbffd_f4da_ede6_e180_fdeb,
                0xbffd_f4da_ede6_e180_fdec,
                0xbffd_f4da_ede6_e180_fdeb,
            ],
            [
                0xbffe_9ce5_e7a9_d3cc_b22e,
                0xbffd_b135_811d_3773_9062,
                0xbffd_b135_811d_3773_9063,
                0xbffd_b135_811d_3773_9062,
            ],
        ];
        // In both tables the series result enters the product with P rounded to 64 bits (a
        // multiplier operand) and the product is cut to 67 bits: four operands the exact body
        // misses (holdout operands 0x87e1b001 and 0x87e1b002, same host, 2026-12-06, lane x87e).
        let operand: [[u128; 4]; 4] = [
            [
                0x3ffd_ddb7_7d9d_af01_24f5,
                0x3ffd_b33d_26f7_12c4_d43f,
                0x3ffd_b33d_26f7_12c4_d43e,
                0x3ffd_b33d_26f7_12c4_d43f,
            ],
            [
                0xbffd_9fd8_226e_cbed_0868,
                0xbffc_c741_4dec_b108_3a11,
                0xbffc_c741_4dec_b108_3a12,
                0xbffc_c741_4dec_b108_3a11,
            ],
            [
                0x3ffe_aed1_e3d9_4385_a8e9,
                0x3ffe_9af8_629c_b7c3_843d,
                0x3ffe_9af8_629c_b7c3_843d,
                0x3ffe_9af8_629c_b7c3_843e,
            ],
            [
                0xbffe_bb77_47b1_3637_aae1,
                0xbffd_cbcd_72fe_3fec_fcf2,
                0xbffd_cbcd_72fe_3fec_fcf2,
                0xbffd_cbcd_72fe_3fec_fcf1,
            ],
        ];
        // P is 1 + T rounded to 64 bits, not 2^(s c) rounded: the three entries where the two
        // differ (j = 31 of the 1/32 table, both signs; j = 30 of the 1/64 table above zero)
        // (holdout operands 0x87e1e001, same host, 2026-12-07, lane x87e).
        let p_from_t: [[u128; 4]; 3] = [
            [
                0x3ffe_fdf0_f44b_a1e9_9c0e,
                0x3ffe_fd27_6462_b956_9fcc,
                0x3ffe_fd27_6462_b956_9fcc,
                0x3ffe_fd27_6462_b956_9fcd,
            ],
            [
                0xbffe_f9e5_eaa2_88c6_7f37,
                0xbffd_fbbc_409f_37e5_a4a6,
                0xbffd_fbbc_409f_37e5_a4a7,
                0xbffd_fbbc_409f_37e5_a4a6,
            ],
            [
                0x3ffd_f6b2_a5d2_1bbc_f24e,
                0x3ffd_cb04_18db_a1c0_65e8,
                0x3ffd_cb04_18db_a1c0_65e7,
                0x3ffd_cb04_18db_a1c0_65e8,
            ],
        ];
        for [x, rn, rd, ru] in table.into_iter().chain(half).chain(operand).chain(p_from_t) {
            let x = value(x);
            assert_ne!(ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(intel::ext_f2xm1(&x, 0x1b3f), value(ru), "{x:?}");
        }
        // The exact values stay: zeros keep their sign.
        assert_eq!(intel::ext_f2xm1(&zero(true), CW_PC64_RN), zero(true));
    }

    /// `F2XM1` on operands where the AMD hardware's result is not the exact rounding, plus the
    /// carry-doubling edge near `0x8ae3_cc7c_6d35_2aa3` and the `-1` / `+1` endpoints: results
    /// under RN, RD and RU read on AuthenticAMD family 23 model 1 (dna-firehorse, CPUID 00800f12,
    /// microcode 0x1000065, 2026-12-06, `x87-atlas canary --listed` and `intervals`). The AMD
    /// model (68-bit rational `[7/6]` approximation of `tanh(x ln 2 / 2)`, dc-gj1cr.4) returns
    /// the hardware's bits under all three.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amd_f2xm1_returns_the_measured_amd_results() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        // Eight canary operands where AMD hardware differs from the exact rounding: (x, RN, RD, RU).
        let rows: [[u128; 4]; 8] = [
            [
                0x3fe0_a44e_e9fe_2327_1f51,
                0x3fdf_e3c7_949e_e945_55e6,
                0x3fdf_e3c7_949e_e945_55e6,
                0x3fdf_e3c7_949e_e945_55e7,
            ],
            [
                0x3fe7_af5c_9b59_da4b_eba3,
                0x3fe6_f31a_5e96_317b_a35a,
                0x3fe6_f31a_5e96_317b_a359,
                0x3fe6_f31a_5e96_317b_a35a,
            ],
            [
                0xbff9_8f0c_ca2b_7f20_04cf,
                0xbff8_c51d_30eb_3073_c0fa,
                0xbff8_c51d_30eb_3073_c0fb,
                0xbff8_c51d_30eb_3073_c0fa,
            ],
            [
                0xbffd_9579_40b0_2a84_785d,
                0xbffc_bb98_1c2f_319a_0e54,
                0xbffc_bb98_1c2f_319a_0e54,
                0xbffc_bb98_1c2f_319a_0e53,
            ],
            [
                0x3ff2_91b0_52b4_1177_2a9d,
                0x3ff1_c9fa_2c0f_251e_4271,
                0x3ff1_c9fa_2c0f_251e_4270,
                0x3ff1_c9fa_2c0f_251e_4271,
            ],
            [
                0xbff5_953d_5628_66cb_67c0,
                0xbff4_cece_f2af_9617_a9ce,
                0xbff4_cece_f2af_9617_a9ce,
                0xbff4_cece_f2af_9617_a9cd,
            ],
            [
                0x3ffd_c505_65a4_869d_0c55,
                0x3ffd_9c82_bc01_595c_0034,
                0x3ffd_9c82_bc01_595c_0034,
                0x3ffd_9c82_bc01_595c_0035,
            ],
            [
                0xbfb9_a541_b8a0_f5f6_138d,
                0xbfb8_e518_2ec8_c659_b5d4,
                0xbfb8_e518_2ec8_c659_b5d5,
                0xbfb8_e518_2ec8_c659_b5d4,
            ],
        ];
        for [x, rn, rd, ru] in rows {
            let x = value(x);
            assert_ne!(ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(amd::ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(amd::ext_f2xm1(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(amd::ext_f2xm1(&x, 0x1b3f), value(ru), "{x:?}");
        }
        // Carry-doubling edge of `x * P0` in 68 bits at 2^-25, tiny x near -2^-80, cross-vendor
        // witness `log2(e)/2`, ±1.0, and inputs from the EXP and signed pow2 maps.
        let edges: [[u128; 4]; 19] = [
            [
                0x3ffe_b32b_7b0a_22d8_6412,
                0x3ffe_9fd6_dab1_7933_0b65,
                0x3ffe_9fd6_dab1_7933_0b64,
                0x3ffe_9fd6_dab1_7933_0b65,
            ],
            [
                0x3ffc_ef6f_87db_fb55_8c6b,
                0x3ffc_b42b_a203_2aaf_da59,
                0x3ffc_b42b_a203_2aaf_da58,
                0x3ffc_b42b_a203_2aaf_da59,
            ],
            [
                0x3ffd_c588_60e4_0772_c396,
                0x3ffd_9cf9_515d_4bbb_b211,
                0x3ffd_9cf9_515d_4bbb_b211,
                0x3ffd_9cf9_515d_4bbb_b212,
            ],
            [
                0xbffd_abb5_06d7_0e00_7b43,
                0xbffc_d465_0a26_7457_fd40,
                0xbffc_d465_0a26_7457_fd41,
                0xbffc_d465_0a26_7457_fd40,
            ],
            [
                0x3fe6_8ae3_cc7c_6d35_2aa2,
                0x3fe5_c08a_cdcc_37f0_c479,
                0x3fe5_c08a_cdcc_37f0_c478,
                0x3fe5_c08a_cdcc_37f0_c479,
            ],
            [
                0x3fe6_8ae3_cc7c_6d35_2aa3,
                0x3fe5_c08a_cdcc_37f0_c47a,
                0x3fe5_c08a_cdcc_37f0_c47a,
                0x3fe5_c08a_cdcc_37f0_c47b,
            ],
            [
                0xbfaf_a217_bead_dbc4_96cb,
                0xbfae_e0b5_512c_5484_4669,
                0xbfae_e0b5_512c_5484_4669,
                0xbfae_e0b5_512c_5484_4668,
            ],
            [
                0x3ffe_b8aa_3b29_5c17_f0bc,
                0x3ffe_a612_98e1_e069_bc97,
                0x3ffe_a612_98e1_e069_bc97,
                0x3ffe_a612_98e1_e069_bc98,
            ],
            [
                0x3fff_8000_0000_0000_0000,
                0x3fff_8000_0000_0000_0000,
                0x3ffe_ffff_ffff_ffff_ffff,
                0x3fff_8000_0000_0000_0000,
            ],
            [
                0xbfff_8000_0000_0000_0000,
                0xbffe_8000_0000_0000_0000,
                0xbffe_8000_0000_0000_0000,
                0xbffe_8000_0000_0000_0000,
            ],
            [
                0x3ffd_cf30_6a98_6eee_cc52,
                0x3ffd_a5c6_d6c3_abc0_7be6,
                0x3ffd_a5c6_d6c3_abc0_7be5,
                0x3ffd_a5c6_d6c3_abc0_7be6,
            ],
            [
                0xbffd_85e9_2e50_12cf_28d0,
                0xbffc_a9c8_f8b3_d713_a6c0,
                0xbffc_a9c8_f8b3_d713_a6c0,
                0xbffc_a9c8_f8b3_d713_a6bf,
            ],
            [
                0x3ffc_e100_0e80_7473_050b,
                0x3ffc_a876_1a5b_54b9_39d1,
                0x3ffc_a876_1a5b_54b9_39d0,
                0x3ffc_a876_1a5b_54b9_39d1,
            ],
            [
                0x3ffb_d88f_9d36_0ff1_6555,
                0x3ffb_9bbf_258f_aa6e_60f5,
                0x3ffb_9bbf_258f_aa6e_60f5,
                0x3ffb_9bbf_258f_aa6e_60f6,
            ],
            [
                0xbffc_ab16_5249_fae4_2111,
                0xbffb_dff5_6ec8_2b11_a206,
                0xbffb_dff5_6ec8_2b11_a206,
                0xbffb_dff5_6ec8_2b11_a205,
            ],
            [
                0x3ffd_95fd_b99c_c028_97a2,
                0x3ffc_e68c_29b8_ad71_cf79,
                0x3ffc_e68c_29b8_ad71_cf79,
                0x3ffc_e68c_29b8_ad71_cf7a,
            ],
            [
                0xbffd_ac83_02f9_9dd9_4dd7,
                0xbffc_d547_3e3c_bb3f_5eb2,
                0xbffc_d547_3e3c_bb3f_5eb2,
                0xbffc_d547_3e3c_bb3f_5eb1,
            ],
            [
                0x3ffc_be4a_eb62_4bb3_e3cf,
                0x3ffc_8cc5_cc67_a1b6_52d8,
                0x3ffc_8cc5_cc67_a1b6_52d8,
                0x3ffc_8cc5_cc67_a1b6_52d9,
            ],
            [
                0xbffd_f300_6c2b_c053_a9d3,
                0xbffd_8f88_b914_4fd1_11fa,
                0xbffd_8f88_b914_4fd1_11fb,
                0xbffd_8f88_b914_4fd1_11fa,
            ],
        ];
        for [x, rn, rd, ru] in edges {
            let x = value(x);
            assert_eq!(amd::ext_f2xm1(&x, CW_PC64_RN), value(rn), "{x:?}");
            assert_eq!(amd::ext_f2xm1(&x, 0x173f), value(rd), "{x:?}");
            assert_eq!(amd::ext_f2xm1(&x, 0x1b3f), value(ru), "{x:?}");
        }
        assert_eq!(amd::ext_f2xm1(&zero(true), CW_PC64_RN), zero(true));
    }

    /// AMD family 23, model 1, stepping 2 (CPUID 00800f12), 2026-12-28.
    /// Successive 68-bit Horner midpoints expose the last numerator term.
    /// Each row gives x, nearest, down and up. The last two also distinguish
    /// the two neighbours of P[3] (dc-gj1cr.4, docs/x87-atlas/CLAIMS.md).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amd_f2xm1_inner_sums() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        // One row per input. Keep the three rounding results aligned.
        #[rustfmt::skip]
        let rows: [[u128; 4]; 20] = [
            // Simultaneous crossings.
            [0x3ffeeb5b29ab85fb666e, 0x3ffee42aa70f0e2e0cef, 0x3ffee42aa70f0e2e0cee, 0x3ffee42aa70f0e2e0cef],
            [0x3ffeed656717cfc4c62b, 0x3ffee6d92b0a1ed90819, 0x3ffee6d92b0a1ed90819, 0x3ffee6d92b0a1ed9081a],
            [0x3ffeefe90e0dcdd9e823, 0x3ffeea2c8554898dc7eb, 0x3ffeea2c8554898dc7eb, 0x3ffeea2c8554898dc7ec],
            [0x3ffef5c230e541b395a1, 0x3ffef1ff54eb07c6aa5b, 0x3ffef1ff54eb07c6aa5a, 0x3ffef1ff54eb07c6aa5b],
            [0x3ffef806db90cd2de999, 0x3ffef510b361b6d5973d, 0x3ffef510b361b6d5973c, 0x3ffef510b361b6d5973d],
            [0x3ffeffa05a657f92e0bf, 0x3ffeff7b78e8cff270fe, 0x3ffeff7b78e8cff270fe, 0x3ffeff7b78e8cff270ff],
            [0xbffef5c7de148692d1c3, 0xbffdf8d150803ab4b812, 0xbffdf8d150803ab4b813, 0xbffdf8d150803ab4b812],
            [0xbffefcee6207c74b2dc3, 0xbffdfddd2edf9118a806, 0xbffdfddd2edf9118a806, 0xbffdfddd2edf9118a805],
            // Further differences during bisection.
            [0x3ffee367a7bac9dd9cfe, 0x3ffed9dac21d24076327, 0x3ffed9dac21d24076326, 0x3ffed9dac21d24076327],
            [0xbffef3d10391f44a481a, 0xbffdf76a0783bc63ac9a, 0xbffdf76a0783bc63ac9a, 0xbffdf76a0783bc63ac99],
            [0xbffefa8f7da3dd4cf197, 0xbffdfc33a4afb0cc45fc, 0xbffdfc33a4afb0cc45fd, 0xbffdfc33a4afb0cc45fc],
            [0xbffefda22c1074edd4ba, 0xbffdfe5ab94ff23160d0, 0xbffdfe5ab94ff23160d1, 0xbffdfe5ab94ff23160d0],
            // Inputs selected after freezing the coefficient.
            [0x3ffee5cfc591d6659733, 0x3ffedcf3d2f2cebf48ab, 0x3ffedcf3d2f2cebf48ab, 0x3ffedcf3d2f2cebf48ac],
            [0x3ffee7301d26155f62b5, 0x3ffedebbaff0ad3126af, 0x3ffedebbaff0ad3126ae, 0x3ffedebbaff0ad3126af],
            [0x3ffef5f8a310330cf5a6, 0x3ffef248c449cbbbccb4, 0x3ffef248c449cbbbccb4, 0x3ffef248c449cbbbccb5],
            [0x3ffefb2dd7e369b8500e, 0x3ffef95c36a66e1bafb5, 0x3ffef95c36a66e1bafb5, 0x3ffef95c36a66e1bafb6],
            [0xbffef26721e48b76b302, 0xbffdf66648616f5bc9ff, 0xbffdf66648616f5bca00, 0xbffdf66648616f5bc9ff],
            [0xbffef43d75aa22fa1440, 0xbffdf7b7acb7762b083a, 0xbffdf7b7acb7762b083a, 0xbffdf7b7acb7762b0839],
            // Upper and lower witnesses from the last part of the bisection.
            [0x3ffef405293d41b14859, 0x3ffeefa8ac04ad6d22cd, 0x3ffeefa8ac04ad6d22cc, 0x3ffeefa8ac04ad6d22cd],
            [0xbffeebe70d5203663a69, 0xbffdf1aefaf628af8111, 0xbffdf1aefaf628af8111, 0xbffdf1aefaf628af8110],
        ];
        for [x, rn, rd, ru] in rows {
            let rz = if x >> 79 != 0 { ru } else { rd };
            for (cw, answer) in [(CW_PC64_RN, rn), (0x173f, rd), (0x1b3f, ru), (0x1f3f, rz)] {
                assert_eq!(amd::ext_f2xm1(&value(x), cw), value(answer), "{x:x} {cw:x}");
            }
        }
    }

    /// The exact tangent reduces by pi/2 from 1 in magnitude: tangents of operands up to 2^63 and
    /// near a multiple of pi/2, against an independent evaluation (Python integers, pi from
    /// Machin's formula at 700 bits; lane x87c, 2026-12-06: 5,000 operands, the 64-bit floor
    /// equal on all, tails within 9 units).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn exact_tan_reduces_large_operands() {
        let value = |h: u128| pack_raw(h >> 79 == 1, (h >> 64) as u16 & 0x7fff, h as u64);
        // (x, negative, exponent, floor)
        let rows: [(u128, bool, i32, u64); 4] = [
            (0xc02c_89c4_28d8_89eb_3061, true, 3, 0x9d55_0c5c_e227_f1bc),
            (0xc03d_deae_71b3_b517_da60, false, 0, 0x8833_da93_cef1_96d1),
            (0x4013_f4f9_f8af_50a4_b220, false, 0, 0x8ed3_1c86_9d46_0b90),
            (0x4013_b9dc_4de7_5ca0_5fbb, false, -47, 0xb27d_8588_a7cc_bba8),
        ];
        for (x, neg, exp, floor) in rows {
            let e = exact_tan(&value(x)).unwrap();
            assert_eq!((e.neg, e.exp, e.floor), (neg, exp, floor), "{x:x}");
        }
    }

    /// The exported exact values (dc-r5jsp) against values computed independently at 90 decimal
    /// digits (Python `decimal`), and rounded once they are the software x87's answers.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn exact_values_carry_their_tail_bits() {
        let half = ext_from_f64(0.5);
        let three = ext_from_f64(3.0);
        let one = ext_one();
        // (value, sign, exponent, floor, tail) with the tail cut toward zero.
        let cases = [
            (
                exact_fyl2x(&one, &three),
                false,
                0,
                0xcae0_0d1c_fdeb_43cf,
                0xd005_8905_0345_d6e8,
            ),
            (
                exact_f2xm1(&half),
                false,
                -2,
                0xd413_cccf_e779_9211,
                0x65f6_26cd_d52a_fa7c,
            ),
            (
                exact_f2xm1(&ext_chs(&half, CW_PC64_RN)),
                true,
                -2,
                0x95f6_1998_0c43_36f7,
                0x4d04_ec99_156a_82c1,
            ),
            (
                exact_fpatan(&one, &one),
                false,
                -1,
                0xc90f_daa2_2168_c234,
                0xc4c6_628b_80dc_1cd1,
            ),
            (
                exact_tan(&half),
                false,
                -1,
                0x8bda_7adf_9a3a_5218,
                0xbcb2_403c_4122_2664,
            ),
        ];
        for (k, (value, neg, exp, floor, tail)) in cases.into_iter().enumerate() {
            let v = value.unwrap();
            assert_eq!(
                (v.neg, v.exp, v.floor, v.exact),
                (neg, exp, floor, false),
                "case {k}"
            );
            assert!(
                v.tail.abs_diff(tail) < EXACT128_TAIL_ERROR,
                "case {k}: {v:?}"
            );
        }
        // An integer logarithm is exact: 3 * log2(8) = 9.
        let nine = exact_fyl2x(&three, &ext_from_f64(8.0)).unwrap();
        assert!(nine.exact && nine.round(0x1b3f) == ext_from_f64(9.0));
        assert_eq!(exact_fyl2x(&three, &one), None);
        assert_eq!(exact_f2xm1(&zero(false)), None);
        // Rounded once, the export is the software x87's answer under each rounding control.
        let x = ext_div(&one, &ext_from_f64(7.0), CW_PC64_RN);
        for cw in [0x133f, 0x173f, 0x1b3f, 0x1f3f] {
            assert_eq!(exact_f2xm1(&x).unwrap().round(cw), ext_f2xm1(&x, cw));
            assert_eq!(
                exact_fyl2x(&x, &three).unwrap().round(cw),
                ext_fyl2x(&x, &three, cw)
            );
            assert_eq!(
                exact_fyl2xp1(&x, &x).unwrap().round(cw),
                ext_fyl2xp1(&x, &x, cw)
            );
            assert_eq!(
                exact_fpatan(&x, &three).unwrap().round(cw),
                ext_fpatan(&x, &three, cw)
            );
            assert_eq!(exact_tan(&x).unwrap().round(cw), ext_tan(&x, cw));
            assert_eq!(exact_sin(&x).unwrap().round(cw), ext_sin(&x, cw));
            assert_eq!(exact_cos(&x).unwrap().round(cw), ext_cos(&x, cw));
        }
    }

    /// The 128-bit constants against independent series: ln 2 = sum 1/(k 2^k), pi by Machin's
    /// formula, sqrt 2 by squaring.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn constants_match_their_series() {
        let mut ln2 = BIG_ZERO;
        for k in 1..200u64 {
            ln2 = ln2.add(Big::from_u64(1).scale2(-(k as i32)).div_small(k));
        }
        assert!(
            (ln2.m as i128 - LN2_M as i128).abs() <= 256 && ln2.e == -1,
            "{ln2:?}"
        );
        let atan_inv = |n: u64| {
            let x = Big::from_u64(1).div_small(n);
            let mut sum = x;
            let mut power = x;
            let mut j = 3u64;
            let mut negative = true;
            loop {
                power = power.div_small(n * n);
                let term = power.div_small(j);
                if negligible(&term, &sum) {
                    break sum;
                }
                sum = if negative {
                    sum.sub(term)
                } else {
                    sum.add(term)
                };
                negative = !negative;
                j += 2;
            }
        };
        let pi = atan_inv(5).scale2(4).sub(atan_inv(239).scale2(2));
        assert!(
            (pi.m as i128 - PI_M as i128).abs() <= 256 && pi.e == 1,
            "{pi:?}"
        );
        let two = Big {
            neg: false,
            e: 0,
            m: SQRT2_M,
        }
        .mul(Big {
            neg: false,
            e: 0,
            m: SQRT2_M,
        });
        assert!(
            two.e == 0 && two.m >= u128::MAX - 8 || two.e == 1 && two.m <= (1 << 127) + 8,
            "{two:?}"
        );
        // The software series against these constants.
        let ln2_series = big_ln(Big::from_u64(2));
        assert!((ln2_series.m as i128 - LN2_M as i128).abs() <= 64);
        let pi_atan = big_atan_unit(Big::from_u64(1)).scale2(2);
        assert!(
            (pi_atan.m as i128 - PI_M as i128).abs() <= 64,
            "{pi_atan:?}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn loads_and_stores_round_trip_every_binary64_class() {
        for bits in [
            0u64,
            1 << 63,
            1,
            0x000f_ffff_ffff_ffff,
            0x0010_0000_0000_0000,
            0x3ff0_0000_0000_0000,
            0x7fef_ffff_ffff_ffff,
            0x7ff0_0000_0000_0000,
            0xfff0_0000_0000_0000,
            0x4009_21fb_5444_2d18,
        ] {
            let x = f64::from_bits(bits);
            assert_eq!(
                ext_to_f64(&ext_from_f64(x), CW_PC64_RN).to_bits(),
                bits,
                "{bits:016x}"
            );
        }
        assert!(ext_to_f64(&ext_from_f64(f64::NAN), CW_PC64_RN).is_nan());
        assert_eq!(ext_bits(&ext_one()), 0x3fff_8000_0000_0000_0000);
    }
}

/// The software x87 against the x87 hardware it stands in for.
#[cfg(all(test, target_arch = "x86_64"))]
mod hardware {
    use super::*;
    use crate::ported::excel_numeric::x87::raw as hw;

    pub(super) struct Rng(pub(super) u64);
    impl Rng {
        pub(super) fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        /// An integer in `lo .. lo + span`.
        pub(super) fn int(&mut self, lo: i32, span: u64) -> i32 {
            lo + (self.next() % span) as i32
        }
        /// A random extended value with a leading exponent in `lo .. lo + span` and a random sign.
        pub(super) fn ext(&mut self, lo: i32, span: u64) -> Ext80 {
            let e = self.int(lo, span);
            let neg = self.next() & 1 == 1;
            pack(neg, e, self.next() | 1 << 63)
        }
        /// As [`Rng::ext`], positive.
        pub(super) fn ext_pos(&mut self, lo: i32, span: u64) -> Ext80 {
            let e = self.int(lo, span);
            pack(false, e, self.next() | 1 << 63)
        }
        /// A positive binary64 with a leading exponent in `lo .. lo + span`.
        pub(super) fn f64_in(&mut self, lo: i32, span: u64) -> f64 {
            let e = (self.int(lo, span) + 1023) as u64;
            f64::from_bits((self.next() & 0x000f_ffff_ffff_ffff) | (e << 52))
        }
        pub(super) fn sign(&mut self) -> f64 {
            if self.next() & 1 == 1 { -1.0 } else { 1.0 }
        }
    }

    /// Native-only: compares with the x87 hardware, which only x86_64 has.
    #[test]
    fn constants_equal_the_rom() {
        assert_eq!(ext_pi(), hw::ext_pi());
        assert_eq!(ext_l2e(), hw::ext_l2e());
        assert_eq!(ext_l2t(), hw::ext_l2t());
        assert_eq!(ext_ln2(), hw::ext_ln2());
        assert_eq!(ext_lg2(), hw::ext_lg2());
        assert_eq!(ext_one(), hw::ext_one());
    }

    /// Runs `n` random cases and counts those where the two results differ, printing the first.
    pub(super) fn count<T: PartialEq + core::fmt::Debug, F: FnMut(&mut Rng) -> (T, T, String)>(
        name: &str,
        n: usize,
        seed: u64,
        mut f: F,
    ) -> usize {
        let mut rng = Rng(seed);
        let mut bad = 0;
        for _ in 0..n {
            let (sw, hwv, what) = f(&mut rng);
            if sw != hwv {
                if bad < 5 {
                    eprintln!("{name}: {what}: software {sw:?} hardware {hwv:?}");
                }
                bad += 1;
            }
        }
        eprintln!("{name}: {bad} of {n} differ");
        bad
    }

    /// Native-only: compares with the x87 hardware, which only x86_64 has.
    #[test]
    fn exact_operations_equal_the_hardware() {
        let n = 100_000;
        let cws = [
            CW_PC64_RN,
            CW_PC53_RN,
            CW_PC24_RN,
            CW_PC64_RN | 0x0C00,
            CW_PC64_RN | 0x0400,
            CW_PC64_RN | 0x0800,
        ];
        let mut total = 0;
        for &cw in &cws {
            total += count(&format!("add cw={cw:04x}"), n, 1, |r| {
                let (a, b) = (r.ext(-20, 40), r.ext(-20, 40));
                (
                    ext_add(&a, &b, cw),
                    hw::ext_add(&a, &b, cw),
                    format!("{a:?} {b:?}"),
                )
            });
            total += count(&format!("sub cw={cw:04x}"), n, 2, |r| {
                let e = r.int(0, 8);
                let (a, b) = (r.ext(e, 1), r.ext(e - 1, 3));
                (
                    ext_sub(&a, &b, cw),
                    hw::ext_sub(&a, &b, cw),
                    format!("{a:?} {b:?}"),
                )
            });
            total += count(&format!("mul cw={cw:04x}"), n, 3, |r| {
                let (a, b) = (r.ext(-20, 40), r.ext(-20, 40));
                (
                    ext_mul(&a, &b, cw),
                    hw::ext_mul(&a, &b, cw),
                    format!("{a:?} {b:?}"),
                )
            });
            total += count(&format!("div cw={cw:04x}"), n, 4, |r| {
                let (a, b) = (r.ext(-20, 40), r.ext(-20, 40));
                (
                    ext_div(&a, &b, cw),
                    hw::ext_div(&a, &b, cw),
                    format!("{a:?} {b:?}"),
                )
            });
            total += count(&format!("sqrt cw={cw:04x}"), n, 5, |r| {
                let a = r.ext_pos(-20, 40);
                (ext_sqrt(&a, cw), hw::ext_sqrt(&a, cw), format!("{a:?}"))
            });
            total += count(&format!("rndint cw={cw:04x}"), n, 6, |r| {
                let a = r.ext(-3, 70);
                (ext_rndint(&a, cw), hw::ext_rndint(&a, cw), format!("{a:?}"))
            });
            total += count(&format!("store cw={cw:04x}"), n, 7, |r| {
                let a = match r.next() % 3 {
                    0 => r.ext(-1100, 2200),
                    1 => r.ext(-1100, 60),
                    _ => r.ext(1018, 8),
                };
                let (s, h) = (ext_to_f64(&a, cw), hw::ext_to_f64(&a, cw));
                (s.to_bits(), h.to_bits(), format!("{a:?}"))
            });
        }
        total += count("scale", n, 8, |r| {
            let a = r.ext(-20, 40);
            let k = ext_from_f64(r.int(-100, 200) as f64 + 0.5);
            (
                ext_scale(&a, &k, CW_PC64_RN),
                hw::ext_scale(&a, &k, CW_PC64_RN),
                format!("{a:?} {k:?}"),
            )
        });
        total += count("prem1", n, 9, |r| {
            let a = ext_from_f64(r.f64_in(-4, 36) * r.sign());
            let m = if r.next() & 1 == 1 {
                ext_pi()
            } else {
                ext_scale(&ext_pi(), &ext_chs(&ext_one(), 0), 0)
            };
            (
                ext_prem1_quo(&a, &m, CW_PC64_RN),
                hw::ext_prem1_quo(&a, &m, CW_PC64_RN),
                format!("{a:?}"),
            )
        });
        assert_eq!(total, 0);
    }

    fn vendor() -> [u8; 12] {
        let id = core::arch::x86_64::__cpuid(0);
        let mut vendor = [0; 12];
        vendor[..4].copy_from_slice(&id.ebx.to_le_bytes());
        vendor[4..8].copy_from_slice(&id.edx.to_le_bytes());
        vendor[8..].copy_from_slice(&id.ecx.to_le_bytes());
        vendor
    }

    /// Native-only: runs the x87 hardware. The four ignore precision control on the hardware:
    /// measured on Intel (docs/x87-atlas/CLAIMS.md, `X87.CTRL.INTEL-6-60.PC-ignored`) and on AMD
    /// (0 of 16,000 on AMD-23-1, dna-firehorse; 0 of 20,000 per instruction in its `settle`), and
    /// asserted on both; another vendor's count is printed, for the atlas to record.
    #[test]
    fn the_four_ignore_precision_control_on_this_processor() {
        let n = 2_000;
        let mut differing = 0;
        for narrow in [CW_PC53_RN, CW_PC24_RN] {
            differing += count("f2xm1 pc", n, 31, |r| {
                let a = r.ext(-40, 40);
                (
                    hw::ext_f2xm1(&a, narrow),
                    hw::ext_f2xm1(&a, CW_PC64_RN),
                    format!("{a:?}"),
                )
            });
            differing += count("fyl2x pc", n, 32, |r| {
                let (y, x) = (r.ext(-8, 16), r.ext_pos(-60, 120));
                (
                    hw::ext_fyl2x(&y, &x, narrow),
                    hw::ext_fyl2x(&y, &x, CW_PC64_RN),
                    format!("{y:?} {x:?}"),
                )
            });
            differing += count("fpatan pc", n, 33, |r| {
                let (y, x) = (r.ext(-40, 80), r.ext(-40, 80));
                (
                    hw::ext_fpatan(&y, &x, narrow),
                    hw::ext_fpatan(&y, &x, CW_PC64_RN),
                    format!("{y:?} {x:?}"),
                )
            });
            differing += count("fptan pc", n, 34, |r| {
                let a = r.ext(-40, 40);
                (
                    hw::ext_tan(&a, narrow),
                    hw::ext_tan(&a, CW_PC64_RN),
                    format!("{a:?}"),
                )
            });
        }
        eprintln!(
            "{}: {differing} of {} results change with precision control",
            String::from_utf8_lossy(&vendor()),
            8 * n
        );
        if vendor() == *b"GenuineIntel" || vendor() == *b"AuthenticAMD" {
            assert_eq!(differing, 0);
        }
    }

    /// Native-only: runs the x87 hardware. Each vendor's FYL2X model against this processor, on
    /// random operands and as LN calls the instruction (`FLDLN2` times the logarithm of a
    /// binary64), under round to nearest and toward zero.
    #[test]
    fn fyl2x_models_against_this_processor() {
        let n = 20_000;
        let mut equal = [[0usize; 2]; 2];
        for (k, cw) in [CW_PC64_RN, CW_PC64_RN | 0x0C00].into_iter().enumerate() {
            let mut rng = Rng(41);
            for i in 0..n {
                let (y, x) = if i % 2 == 0 {
                    (rng.ext(-8, 16), rng.ext_pos(-60, 120))
                } else {
                    (ext_ln2(), ext_from_f64(rng.f64_in(-1000, 2000)))
                };
                let hardware = hw::ext_fyl2x(&y, &x, cw);
                equal[k][0] += (intel::ext_fyl2x(&y, &x, cw) == hardware) as usize;
                equal[k][1] += (amd::ext_fyl2x(&y, &x, cw) == hardware) as usize;
            }
        }
        let vendor = vendor();
        eprintln!(
            "{}: of {n} FYL2X results the Intel model equals {} to nearest and {} toward zero, \
             the AMD model {} and {}",
            String::from_utf8_lossy(&vendor),
            equal[0][0],
            equal[1][0],
            equal[0][1],
            equal[1][1]
        );
        if vendor == *b"GenuineIntel" {
            // INTEL-6-207, 2026-12-25: 20,000 of 20,000 under both control words (the chopped
            // logarithm 19,994 and 19,998 on INTEL-6-60, the exact rounding 18,727 and 18,769).
            for k in 0..2 {
                assert!(
                    equal[k][0] >= n - 2,
                    "Intel model, control word {k}: {}",
                    equal[k][0]
                );
                assert!(equal[k][0] > equal[k][1]);
            }
        } else if vendor == *b"AuthenticAMD" {
            // dc-as2q1, hosts dna-firehorse and kode-fi: AMD differs from the exact rounding on
            // 2.1% of random operands and from Intel on 6.3%. AMD-23-1 (dna-firehorse,
            // 2026-12-06): the AMD model (still the exact rounding) equals 19,575 to nearest and
            // 19,606 toward zero, the Intel model 18,744 and 18,727. A floor under both control
            // words, so a change to the AMD model cannot lose ground unseen.
            for k in 0..2 {
                assert!(
                    equal[k][1] >= n * 97 / 100,
                    "AMD model, control word {k}: {}",
                    equal[k][1]
                );
                assert!(equal[k][1] > equal[k][0]);
            }
        }
    }

    /// Native-only: runs the x87 hardware. Each vendor's F2XM1 model against this processor, on
    /// random operands of either sign below 1/2 in magnitude and as EXP calls the instruction
    /// (the fraction FRNDINT leaves, in [0, 1/2)), under round to nearest and toward zero.
    #[test]
    fn f2xm1_models_against_this_processor() {
        let n = 20_000;
        let mut equal = [[0usize; 2]; 2];
        for (k, cw) in [CW_PC64_RN, CW_PC64_RN | 0x0C00].into_iter().enumerate() {
            let mut rng = Rng(43);
            for i in 0..n {
                let x = if i % 2 == 0 {
                    rng.ext(-40, 39)
                } else {
                    rng.ext_pos(-62, 61)
                };
                let hardware = hw::ext_f2xm1(&x, cw);
                equal[k][0] += (intel::ext_f2xm1(&x, cw) == hardware) as usize;
                equal[k][1] += (amd::ext_f2xm1(&x, cw) == hardware) as usize;
            }
        }
        let vendor = vendor();
        eprintln!(
            "{}: of {n} F2XM1 results the Intel model equals {} to nearest and {} toward zero, \
             the AMD model {} and {}",
            String::from_utf8_lossy(&vendor),
            equal[0][0],
            equal[1][0],
            equal[0][1],
            equal[1][1]
        );
        if vendor == *b"GenuineIntel" {
            // INTEL-6-207, 2026-12-27: 20,000 of 20,000 under both control words. The recorded
            // operands above also pin the series and table roundings.
            for k in 0..2 {
                assert!(
                    equal[k][0] >= n - 2,
                    "Intel model, control word {k}: {}",
                    equal[k][0]
                );
                assert!(equal[k][0] > equal[k][1]);
            }
        } else if vendor == *b"AuthenticAMD" {
            // AMD-23-1 (dna-firehorse, 2026-12-06): the 68-bit rational model equals 19,993 to
            // nearest and 19,991 toward zero (exact rounding 19,470 and 19,494; Intel model
            // 18,057 and 18,130).
            for k in 0..2 {
                assert!(
                    equal[k][1] >= n * 995 / 1000,
                    "AMD model, control word {k}: {}",
                    equal[k][1]
                );
                assert!(equal[k][1] > equal[k][0]);
            }
        }
    }

    /// Native-only: compares with the x87 hardware, which only x86_64 has.
    #[test]
    #[ignore]
    fn transcendental_operations_against_the_hardware() {
        let n: usize = std::env::var("SOFT87_N")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(100_000);
        let cw = CW_PC64_RN;
        count("f2xm1 [0,1/2]", n, 11, |r| {
            let a = r.ext_pos(-3, 2);
            (ext_f2xm1(&a, cw), hw::ext_f2xm1(&a, cw), format!("{a:?}"))
        });
        count("fyl2x ln2*log2(x)", n, 12, |r| {
            let x = ext_from_f64(r.f64_in(-30, 60));
            (
                ext_fyl2x(&ext_ln2(), &x, cw),
                hw::ext_fyl2x(&ext_ln2(), &x, cw),
                format!("{x:?}"),
            )
        });
        count("fyl2x y*log2(x)", n, 13, |r| {
            let x = ext_from_f64(r.f64_in(-30, 60));
            let y = r.ext(-5, 10);
            (
                ext_fyl2x(&y, &x, cw),
                hw::ext_fyl2x(&y, &x, cw),
                format!("{y:?} {x:?}"),
            )
        });
        count("fpatan(x,1)", n, 14, |r| {
            let x = ext_from_f64(r.f64_in(-30, 30) * r.sign());
            (
                ext_fpatan(&x, &ext_one(), cw),
                hw::ext_fpatan(&x, &ext_one(), cw),
                format!("{x:?}"),
            )
        });
        count("fsin |r|<=pi/2", n, 15, |r| {
            let a = r.ext(-5, 6);
            (ext_sin(&a, cw), hw::ext_sin(&a, cw), format!("{a:?}"))
        });
        count("fcos |r|<=pi/4", n, 16, |r| {
            let a = r.ext(-6, 6);
            (ext_cos(&a, cw), hw::ext_cos(&a, cw), format!("{a:?}"))
        });
        count("fptan |r|<=pi/4", n, 17, |r| {
            let a = r.ext(-6, 6);
            (ext_tan(&a, cw), hw::ext_tan(&a, cw), format!("{a:?}"))
        });
    }
}

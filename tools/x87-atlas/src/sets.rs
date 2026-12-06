//! The input sets of the first version: index-addressed like a `dnacalc-gen/1` space (`len()` and
//! `at(i)`), drawn with the one counter generator of the smart fuzzer
//! (tools/calc-verdict/src/generator/counter.rs: key = SHA-256 of `dnacalc-gen/1`, batch, axis,
//! seed; one draw is one call). The batch name is `x87/<INST>/<set>`, the axes are `a` and `b`,
//! the seed is 1. They are written in Rust here until the recipe language carries 80-bit operands
//! (docs/x87-atlas/HARNESS.md, section 3); the same names and draws are to be kept then.

use crate::counter::{Counter, position};
use crate::hw::{Inst, Shape};
use crate::soft87::Ext80;
use crate::{CW_PC24, CW_PC53, CW_RD, CW_RN, CW_RU, CW_RZ, ext, raw};

/// Version 2 is version 1 (454 lines, the same digests) plus the memory and integer forms of the
/// arithmetic, the narrow loads, FILD, FBLD, FCOMI, FUCOMI and FISTTP m32 and m16. Version 3 is
/// version 2 (862 lines, the same digests) plus the walk and chain sets under round-down and
/// round-up (dc-r5jsp): with round-to-nearest they bound each row's internal value. Version 4 is
/// version 3 (886 lines, the same sets and argument digests) with FPTAN and FSINCOS recorded as
/// the processor leaves them when they push nothing (C2 set for an operand outside +-2^63): one
/// result, the operand, where version 3 also stored an empty register (the real indefinite) as
/// the first result (dc-gj1cr.11). Answer digests of those rows differ from earlier files.
pub const VERSION: &str = "x87-canary/4";

pub const ALL_CW: &[u16] = &[CW_RN, CW_RD, CW_RU, CW_RZ, CW_PC53, CW_PC24];
pub const RN_ONLY: &[u16] = &[CW_RN];
/// Round-to-nearest, then down and up: the interval probe's three (docs/x87-atlas/PLAN.md).
pub const RN_RD_RU: &[u16] = &[CW_RN, CW_RD, CW_RU];

/// An exponent range `lo..=hi` and whether the sign is drawn.
pub type Range = (i32, i32, bool);

#[derive(Clone, Copy)]
pub enum Kind {
    /// Random 64-bit significands, exponents uniform in each range.
    Random { a: Range, b: Range },
    /// As `Random` with 53-bit significands (binary64 operands, as Excel's chains load them);
    /// a fixed value replaces the operand whose `fixed` entry is set.
    Chain {
        a: Range,
        b: Range,
        fixed_a: Option<Ext80>,
        fixed_b: Option<Ext80>,
    },
    /// Consecutive 64-bit significands from each centre; the other operand is 1.0.
    Walk {
        centres: &'static [(u16, u64)],
        steps: u64,
        vary_a: bool,
    },
    /// Every special encoding, or every pair of them for two operands.
    Special,
    /// A memory operand in `b` (the low bytes of the image). `wide` draws every bit pattern (the
    /// loads); otherwise a binary32 or binary64 with its exponent in -30..30. `a` as in `Random`.
    Mem { a: Range, form: Form, wide: bool },
    /// Every special memory operand of the form; with `with_a`, against each of seven values of
    /// ST(0).
    MemSpecial { form: Form, with_a: bool },
}

/// The format of a memory operand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    F32,
    F64,
    I16,
    I32,
    I64,
    Bcd,
}

impl Form {
    /// Bits of an integer form.
    fn width(self) -> u32 {
        match self {
            Form::I16 => 16,
            Form::I32 | Form::F32 => 32,
            _ => 64,
        }
    }
}

/// Special binary32 operands: zeros, denormals, the smallest and largest normal, 1, infinities,
/// signalling and quiet NaNs.
const SPECIAL_F32: &[u32] = &[
    0x0000_0000,
    0x8000_0000,
    0x0000_0001,
    0x007f_ffff,
    0x8000_0001,
    0x0080_0000,
    0x3f80_0000,
    0xbf80_0000,
    0x7f7f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7f80_0001,
    0x7fbf_ffff,
    0x7fc0_0000,
    0xffc0_0000,
    0x7fff_ffff,
    0xffa0_0001,
];
/// The same classes in binary64.
const SPECIAL_F64: &[u64] = &[
    0x0000_0000_0000_0000,
    0x8000_0000_0000_0000,
    0x0000_0000_0000_0001,
    0x000f_ffff_ffff_ffff,
    0x8000_0000_0000_0001,
    0x0010_0000_0000_0000,
    0x3ff0_0000_0000_0000,
    0xbff0_0000_0000_0000,
    0x7fef_ffff_ffff_ffff,
    0x7ff0_0000_0000_0000,
    0xfff0_0000_0000_0000,
    0x7ff0_0000_0000_0001,
    0x7ff7_ffff_ffff_ffff,
    0x7ff8_0000_0000_0000,
    0xfff8_0000_0000_0000,
    0x7fff_ffff_ffff_ffff,
    0xfff4_0000_0000_0001,
];
/// Special integers per width: 0, 1, -1, the largest, the smallest, the smallest plus one.
const SPECIAL_INTS: u64 = 6;
/// Special packed BCD operands (sign and two digits, then sixteen digits): zeros, 1, the largest
/// magnitudes, then four the manuals leave undefined: three with a digit above 9 and one whose
/// ignored bits 72..78 are not zero (its digits are valid, so it is modelled).
const SPECIAL_BCD: &[(u16, u64)] = &[
    (0x0000, 0x0000_0000_0000_0000),
    (0x8000, 0x0000_0000_0000_0000),
    (0x0000, 0x0000_0000_0000_0001),
    (0x0099, 0x9999_9999_9999_9999),
    (0x8099, 0x9999_9999_9999_9999),
    (0x0000, 0x0000_0000_0000_000a),
    (0x00ff, 0xffff_ffff_ffff_ffff),
    (0xffff, 0xc000_0000_0000_0000),
    (0x7f12, 0x3456_7890_1234_5678),
];
/// The ST(0) values the special memory operands are combined with: 1, -0, a denormal, the largest
/// normal, infinity, a signalling NaN and a quiet NaN with a payload.
const SPECIAL_A: &[(u16, u64)] = &[
    (0x3fff, 0x8000_0000_0000_0000),
    (0x8000, 0x0000_0000_0000_0000),
    (0x0000, 0x0000_0000_0000_0001),
    (0x7ffe, 0xffff_ffff_ffff_ffff),
    (0x7fff, 0x8000_0000_0000_0000),
    (0x7fff, 0x8000_0000_0000_0001),
    (0x7fff, 0xc000_0000_0000_0001),
];

fn special_count(form: Form) -> u64 {
    match form {
        Form::F32 => SPECIAL_F32.len() as u64,
        Form::F64 => SPECIAL_F64.len() as u64,
        Form::I16 | Form::I32 | Form::I64 => SPECIAL_INTS,
        Form::Bcd => SPECIAL_BCD.len() as u64,
    }
}

fn special_image(form: Form, k: u64) -> Ext80 {
    let k = k as usize;
    match form {
        Form::F32 => raw(0, SPECIAL_F32[k] as u64),
        Form::F64 => raw(0, SPECIAL_F64[k]),
        Form::I16 | Form::I32 | Form::I64 => {
            let w = form.width();
            let mask = u64::MAX >> (64 - w);
            let smallest = 1u64 << (w - 1);
            raw(0, [0, 1, mask, smallest - 1, smallest, smallest + 1][k])
        }
        Form::Bcd => raw(SPECIAL_BCD[k].0, SPECIAL_BCD[k].1),
    }
}

/// A memory image for a drawn operand.
fn mem_image(batch: &str, form: Form, wide: bool, idx: u64) -> Ext80 {
    let bits = Counter::new(batch, "b", 1, "\nbits").word(idx);
    match form {
        Form::F32 if wide => raw(0, bits >> 32),
        Form::F64 if wide => raw(0, bits),
        Form::F32 | Form::F64 => {
            let e = -30 + position(Counter::new(batch, "b", 1, "").word(idx), 61) as i64;
            let sign = bits >> 63;
            if form == Form::F32 {
                raw(
                    0,
                    sign << 31 | ((e + 127) as u64) << 23 | (bits >> 9 & 0x7f_ffff),
                )
            } else {
                raw(
                    0,
                    sign << 63 | ((e + 1023) as u64) << 52 | (bits >> 9 & 0xf_ffff_ffff_ffff),
                )
            }
        }
        Form::I16 => raw(0, bits >> 48),
        Form::I32 => raw(0, bits >> 32),
        Form::I64 => raw(0, bits),
        Form::Bcd => {
            // Eighteen decimal digits from the nibbles of two words, and a sign.
            let more = Counter::new(batch, "b", 1, "\nbcd-high").word(idx);
            let mut low = 0u64;
            for k in 0..16 {
                low |= ((bits >> (4 * k) & 0xf) % 10) << (4 * k);
            }
            let high = ((more & 0xf) % 10) | ((more >> 4 & 0xf) % 10) << 4;
            raw(((more >> 63) as u16) << 15 | high as u16, low)
        }
    }
}

#[derive(Clone, Copy)]
pub struct Set {
    pub inst: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    pub n: u64,
    pub cws: &'static [u16],
}

/// The special and edge encodings (sign and exponent, significand).
pub const SPECIALS: &[(u16, u64)] = &[
    (0x0000, 0x0000_0000_0000_0000), // +0
    (0x8000, 0x0000_0000_0000_0000), // -0
    (0x0000, 0x0000_0000_0000_0001), // smallest denormal
    (0x0000, 0x7fff_ffff_ffff_ffff), // largest denormal
    (0x8000, 0x0000_0000_0000_0001), // negative denormal
    (0x0000, 0x8000_0000_0000_0000), // pseudo-denormal (exponent 0, integer bit 1)
    (0x0000, 0xc000_0000_0000_0001), // pseudo-denormal
    (0x0001, 0x8000_0000_0000_0000), // smallest normal
    (0x3fff, 0x4000_0000_0000_0000), // unnormal (integer bit 0, exponent nonzero)
    (0x3fff, 0x0000_0000_0000_0000), // unnormal with zero significand (pseudo-zero)
    (0x0001, 0x0000_0000_0000_0001), // unnormal at the smallest exponent
    (0xbfff, 0x7fff_ffff_ffff_ffff), // negative unnormal
    (0x3fff, 0x8000_0000_0000_0000), // 1
    (0xbfff, 0x8000_0000_0000_0000), // -1
    (0x3ffe, 0x8000_0000_0000_0000), // 0.5
    (0xbffe, 0x8000_0000_0000_0000), // -0.5
    (0x4000, 0x8000_0000_0000_0000), // 2
    (0x4000, 0xc000_0000_0000_0000), // 3
    (0x3fff, 0xc000_0000_0000_0000), // 1.5
    (0x4002, 0xa000_0000_0000_0000), // 10
    (0x3ffb, 0xcccc_cccc_cccc_cccd), // 0.1
    (0x3ffe, 0xffff_ffff_ffff_ffff), // 1 - 2^-64
    (0x3fff, 0x8000_0000_0000_0001), // 1 + 2^-63
    (0x3f9b, 0x8000_0000_0000_0000), // 2^-100
    (0x3ffd, 0x95f6_1998_0c43_36f7), // 1 - sqrt(2)/2, FYL2XP1's bound
    (0x3ffd, 0x95f6_1998_0c43_36f8), // one unit above it
    (0x3ffe, 0xc90f_daa2_2168_c235), // pi/4 (FLDPI's significand)
    (0x3fff, 0xc90f_daa2_2168_c235), // pi/2
    (0x4000, 0xc90f_daa2_2168_c235), // pi
    (0x403d, 0xffff_ffff_ffff_ffff), // 2^63 - 1/2... the largest value below 2^63
    (0x403e, 0x8000_0000_0000_0000), // 2^63
    (0x403f, 0x8000_0000_0000_0000), // 2^64
    (0x7ffe, 0xffff_ffff_ffff_ffff), // largest normal
    (0xfffe, 0xffff_ffff_ffff_ffff), // most negative normal
    (0x7fff, 0x8000_0000_0000_0000), // +infinity
    (0xffff, 0x8000_0000_0000_0000), // -infinity
    (0x7fff, 0x0000_0000_0000_0000), // pseudo-infinity
    (0x7fff, 0x0000_0000_0000_0001), // pseudo-NaN
    (0x7fff, 0x7fff_ffff_ffff_ffff), // pseudo-NaN
    (0x7fff, 0x8000_0000_0000_0001), // signalling NaN, smallest payload
    (0x7fff, 0xbfff_ffff_ffff_ffff), // signalling NaN, largest payload
    (0xffff, 0xa000_0000_0000_0000), // negative signalling NaN
    (0x7fff, 0xc000_0000_0000_0000), // quiet NaN, zero payload
    (0x7fff, 0xc000_0000_0000_0001), // quiet NaN, small payload
    (0x7fff, 0xffff_ffff_ffff_ffff), // quiet NaN, largest payload
    (0xffff, 0xc000_0000_0000_0000), // real indefinite
    (0xffff, 0xe000_0000_0000_0123), // negative quiet NaN with a payload
];

fn one() -> Ext80 {
    ext(false, 0, 1 << 63)
}

fn draw(batch: &str, axis: &str, range: Range, idx: u64, bits53: bool) -> Ext80 {
    let (lo, hi, signed) = range;
    let e = lo
        + position(
            Counter::new(batch, axis, 1, "").word(idx),
            (hi - lo + 1) as u64,
        ) as i32;
    let mut sig = Counter::new(batch, axis, 1, "\nsig64").word(idx) | (1 << 63);
    if bits53 {
        sig &= !0x7ff;
    }
    let neg = signed && Counter::new(batch, axis, 1, "\nsign").word(idx) & 1 == 1;
    ext(neg, e, sig)
}

impl Set {
    pub fn len(&self) -> u64 {
        self.n
    }

    pub fn at(&self, idx: u64) -> (Ext80, Ext80) {
        let batch = format!("x87/{}/{}", self.inst, self.name);
        match self.kind {
            Kind::Random { a, b } => (
                draw(&batch, "a", a, idx, false),
                draw(&batch, "b", b, idx, false),
            ),
            Kind::Chain {
                a,
                b,
                fixed_a,
                fixed_b,
            } => (
                fixed_a.unwrap_or_else(|| draw(&batch, "a", a, idx, true)),
                fixed_b.unwrap_or_else(|| draw(&batch, "b", b, idx, true)),
            ),
            Kind::Walk {
                centres,
                steps,
                vary_a,
            } => {
                let (se, sig) = centres[(idx / steps) as usize];
                let v = raw(se, sig.wrapping_add(idx % steps) | (1 << 63));
                if vary_a { (v, one()) } else { (one(), v) }
            }
            Kind::Special => {
                let k = SPECIALS.len() as u64;
                let s = |j: u64| raw(SPECIALS[j as usize].0, SPECIALS[j as usize].1);
                if self.n == k {
                    (one(), s(idx))
                } else {
                    (s(idx / k), s(idx % k))
                }
            }
            Kind::Mem { a, form, wide } => (
                draw(&batch, "a", a, idx, false),
                mem_image(&batch, form, wide, idx),
            ),
            Kind::MemSpecial { form, with_a } => {
                let k = special_count(form);
                let a = if with_a {
                    let (se, sig) = SPECIAL_A[(idx / k) as usize];
                    raw(se, sig)
                } else {
                    one()
                };
                (a, special_image(form, idx % k))
            }
        }
    }
}

const R: u64 = 4096;
const WALK: u64 = 1024;
/// Walk centres below 1: near 2^-20, 0.1, 0.3 and 0.7.
const CENTRES_UNIT: &[(u16, u64)] = &[
    (0x3feb, 0xb504_f333_f9de_6484),
    (0x3ffb, 0xcccc_cccc_cccc_cccd),
    (0x3ffd, 0x9999_9999_9999_999a),
    (0x3ffe, 0xb333_3333_3333_3333),
];
/// Walk centres for a logarithm's operand: 0.75, just above 1, 1.4 and 10.
const CENTRES_LOG: &[(u16, u64)] = &[
    (0x3ffe, 0xc000_0000_0000_0000),
    (0x3fff, 0x8000_0000_0100_0000),
    (0x3fff, 0xb333_3333_3333_3333),
    (0x4002, 0xa000_0000_0000_0000),
];

/// The memory format an instruction's name gives: `FI...` forms read integers, `.M32` and `.M64`
/// otherwise binary32 and binary64, FBLD packed BCD.
pub fn form_of(name: &str) -> Form {
    let integer = name.starts_with("FI");
    match name.rsplit('.').next().unwrap() {
        "M16" => Form::I16,
        "M32" if integer => Form::I32,
        "M64" if integer => Form::I64,
        "M32" => Form::F32,
        "M64" => Form::F64,
        _ => Form::Bcd,
    }
}

/// The longitudinal sets of an instruction.
pub fn sets_for(i: &Inst) -> Vec<Set> {
    let set = |name, kind, n, cws| Set {
        inst: i.name,
        name,
        kind,
        n,
        cws,
    };
    if i.shape == Shape::BinaryMem || i.shape == Shape::Load {
        let form = form_of(i.name);
        let with_a = i.shape == Shape::BinaryMem;
        let wide = !with_a;
        let specials = special_count(form) * if with_a { SPECIAL_A.len() as u64 } else { 1 };
        return vec![
            set(
                "random",
                Kind::Mem {
                    a: (-40, 40, true),
                    form,
                    wide,
                },
                R,
                ALL_CW,
            ),
            set(
                "special",
                Kind::MemSpecial { form, with_a },
                specials,
                ALL_CW,
            ),
        ];
    }
    let random = |a: Range, b: Range| set("random", Kind::Random { a, b }, R, ALL_CW);
    let any: Range = (-40, 40, true);
    let unit: Range = (-40, -1, true);
    let k = SPECIALS.len() as u64;
    let special = set(
        "special",
        Kind::Special,
        if i.arity() == 2 { k * k } else { k },
        ALL_CW,
    );
    let walk = |centres, vary_a| {
        set(
            "walk",
            Kind::Walk {
                centres,
                steps: WALK,
                vary_a,
            },
            4 * WALK,
            RN_RD_RU,
        )
    };
    let chain = |name, a: Range, b: Range, fixed_a, fixed_b| {
        set(
            name,
            Kind::Chain {
                a,
                b,
                fixed_a,
                fixed_b,
            },
            R,
            RN_RD_RU,
        )
    };
    let dbl: Range = (-1022, 1023, false);
    let mut sets = match i.name {
        "FADD" | "FSUB" | "FSUBR" | "FMUL" | "FDIV" | "FDIVR" | "FCOM" | "FUCOM" | "FCOMI"
        | "FUCOMI" => {
            vec![random(any, any)]
        }
        "FSQRT" => vec![random(any, (-80, 80, false))],
        "FPREM" | "FPREM1" => vec![random((-2, 2, true), (0, 70, true))],
        "FRNDINT" | "FISTP.M64" | "FISTTP.M64" => vec![random(any, (-3, 66, true))],
        "FISTP.M32" | "FISTTP.M32" => vec![random(any, (-3, 34, true))],
        "FISTP.M16" | "FISTTP.M16" => vec![random(any, (-3, 18, true))],
        "FBSTP" => vec![random(any, (-3, 62, true))],
        "FSTP.M64" => vec![random(any, (-1080, 1030, true))],
        "FSTP.M32" => vec![random(any, (-155, 130, true))],
        "FSCALE" => vec![random((-2, 13, true), any)],
        "FXTRACT" | "FABS" | "FCHS" | "FXAM" | "FTST" => vec![random(any, (-200, 200, true))],
        "F2XM1" => vec![random(any, (-70, -1, true)), walk(CENTRES_UNIT, false)],
        "FYL2X" => vec![
            random((-8, 8, true), (-64, 64, false)),
            walk(CENTRES_LOG, false),
            // LN and LOG10 as Excel's chains call them: FLDLN2 or FLDLG2 times log2 of a binary64.
            chain("chain-ln", any, dbl, Some(crate::soft87::ext_ln2()), None),
            chain(
                "chain-log10",
                any,
                dbl,
                Some(crate::soft87::ext_lg2()),
                None,
            ),
        ],
        "FYL2XP1" => vec![
            random((-8, 8, true), (-70, -3, true)),
            walk(CENTRES_UNIT, false),
        ],
        "FPATAN" => vec![
            random(any, any),
            walk(CENTRES_UNIT, true),
            // ATAN as Excel's chains call it: FPATAN(x, 1) for |x| <= 1, FPATAN(1, |x|) above.
            chain("chain-atan", (-60, -1, true), any, None, Some(one())),
            chain("chain-atan-reduced", any, (0, 60, false), Some(one()), None),
        ],
        "FPTAN" | "FSIN" | "FCOS" | "FSINCOS" => vec![
            random(any, unit),
            walk(CENTRES_UNIT, false),
            set(
                "wide",
                Kind::Random {
                    a: any,
                    b: (0, 62, true),
                },
                R,
                RN_ONLY,
            ),
        ],
        _ => vec![],
    };
    if i.shape == Shape::Const {
        sets.push(set("const", Kind::Random { a: any, b: any }, 1, ALL_CW));
    } else {
        sets.push(special);
    }
    sets
}

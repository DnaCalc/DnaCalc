//! The map sets (docs/x87-atlas/PLAN.md, section 5.3 step 1): per call shape of calc-func's
//! chains (PLAN.md 5.1), operands drawn over the shape's whole domain, each under RN, RD and RU,
//! with a digest per chunk of 65,536 rows and the rows equal for the exact rounding and the Intel
//! model. `--listed <dir>` writes the rows the Intel model misses.

use crate::counter::{Counter, position};
use crate::hw;
use crate::sha256::sha256_hex;
use crate::soft87::{self, Ext80};
use crate::{CW_RD, CW_RN, CW_RU, Model, answer_row, arg_row, ext, hex, model};
use std::io::Write;

/// Version of the map sets: a change of a draw is a new name. Version 2 is version 1 (the same
/// draws and digests) plus the FPATAN and FPTAN shapes.
pub const MAP_VERSION: &str = "x87-map/2";

/// Rows per chunk digest.
pub const CHUNK: u64 = 65_536;

/// A call shape: how its operands are drawn.
#[derive(Clone, Copy)]
pub struct Shape {
    pub inst: &'static str,
    pub name: &'static str,
    /// `a` (ST(1)): a fixed value, or a binary64 drawn with exponents `lo..=hi`, signed or not.
    pub a: Draw,
    /// `b` (ST(0)).
    pub b: Draw,
}

#[derive(Clone, Copy)]
pub enum Draw {
    None,
    Fixed(fn() -> Ext80),
    /// A binary64 (53-bit significand): exponents, signed.
    F64(i32, i32, bool),
    /// A 64-bit significand: exponents, signed.
    Ext(i32, i32, bool),
    /// As `Ext`, with the significand of the top exponent below a bound (exclusive).
    ExtBelow(i32, i32, u64, bool),
}

fn ln2() -> Ext80 {
    soft87::ext_ln2()
}
fn lg2() -> Ext80 {
    soft87::ext_lg2()
}
fn one() -> Ext80 {
    soft87::ext_one()
}

/// The significand of FLDPI / 4 (FLDPI's under RN, 0xC90FDAA22168C235): the bound of the FPREM1
/// remainder against FLDPI / 2.
const PI4_SIG: u64 = 0xC90F_DAA2_2168_C235;

/// The call shapes of the four (PLAN.md 5.1).
pub const SHAPES: &[Shape] = &[
    // LN and the internal logarithms: FLDLN2 times log2 of a positive binary64.
    Shape {
        inst: "FYL2X",
        name: "map-ln",
        a: Draw::Fixed(ln2),
        b: Draw::F64(-1022, 1023, false),
    },
    // LOG10: FLDLG2 times log2 of a positive binary64.
    Shape {
        inst: "FYL2X",
        name: "map-log10",
        a: Draw::Fixed(lg2),
        b: Draw::F64(-1022, 1023, false),
    },
    // The direct power: the exponent (a binary64, |y| < 2^11) times log2 of the base.
    Shape {
        inst: "FYL2X",
        name: "map-pow",
        a: Draw::F64(-30, 10, true),
        b: Draw::F64(-1022, 1023, false),
    },
    // EXP and every exp_ext: the fraction FRNDINT leaves, negated when negative: [0, 1/2).
    Shape {
        inst: "F2XM1",
        name: "map-exp",
        a: Draw::None,
        b: Draw::Ext(-62, -2, false),
    },
    // The direct power's pow2: the fraction of either sign, |f| < 1/2.
    Shape {
        inst: "F2XM1",
        name: "map-pow2",
        a: Draw::None,
        b: Draw::Ext(-62, -2, true),
    },
    // ATAN (and ATAN2 from a ratio of 2^-26 up, through the stored binary64 ratio): FPATAN(x, 1)
    // of a binary64 x. Exponents -60 to 60 hold every path (the cut quotient below 2^-40, the
    // direct arctangent, the table, pi/2 less the angle above 1, and its saturation).
    Shape {
        inst: "FPATAN",
        name: "map-atan",
        a: Draw::F64(-60, 60, true),
        b: Draw::Fixed(one),
    },
    // The magnitude-reduced ATAN: FPATAN(1, |x|) of a binary64 magnitude above 1.
    Shape {
        inst: "FPATAN",
        name: "map-atan-reduced",
        a: Draw::Fixed(one),
        b: Draw::F64(0, 60, false),
    },
    // ATAN2 below a ratio of 2^-26: FPATAN of the 80-bit quotient y / x, and 1.
    Shape {
        inst: "FPATAN",
        name: "map-atan2",
        a: Draw::Ext(-80, -27, true),
        b: Draw::Fixed(one),
    },
    // TAN and the sine and cosine chains: FPTAN of the FPREM1 remainder against FLDPI / 2,
    // magnitude at most FLDPI / 4.
    Shape {
        inst: "FPTAN",
        name: "map-tan",
        a: Draw::None,
        b: Draw::ExtBelow(-62, -1, PI4_SIG, true),
    },
];

fn draw(batch: &str, axis: &str, d: Draw, idx: u64, seed: u64) -> Ext80 {
    let (lo, hi, signed, bits53, below) = match d {
        Draw::None => return ext(false, 0, 1 << 63),
        Draw::Fixed(f) => return f(),
        Draw::F64(lo, hi, s) => (lo, hi, s, true, None),
        Draw::Ext(lo, hi, s) => (lo, hi, s, false, None),
        Draw::ExtBelow(lo, hi, cap, s) => (lo, hi, s, false, Some(cap)),
    };
    let e = lo + position(Counter::new(batch, axis, seed, "").word(idx), (hi - lo + 1) as u64) as i32;
    let word = Counter::new(batch, axis, seed, "\nsig64").word(idx);
    let mut sig = word | (1 << 63);
    if bits53 {
        sig &= !0x7ff;
    }
    if let (Some(cap), true) = (below, e == hi) {
        sig = (1 << 63) + position(word, cap - (1 << 63));
    }
    let neg = signed && Counter::new(batch, axis, seed, "\nsign").word(idx) & 1 == 1;
    ext(neg, e, sig)
}

impl Shape {
    /// Operands of row `idx`; seed 1 is the map, any other seed a holdout drawn later.
    pub fn at(&self, idx: u64, seed: u64) -> (Ext80, Ext80) {
        let batch = format!("x87/{}/{}", self.inst, self.name);
        (
            draw(&batch, "a", self.a, idx, seed),
            draw(&batch, "b", self.b, idx, seed),
        )
    }
}

/// `map [--only <set>] [--rows <n>] [--listed <dir>] [--seed <s>]`: seed 1 (the default) is the
/// map; a holdout uses a seed fixed after the model it tests was frozen.
pub fn run(args: &[String]) {
    let mut only: Option<String> = None;
    let mut microcode: Option<String> = None;
    let mut n: u64 = 1 << 22;
    let mut listed_dir: Option<String> = None;
    let mut seed: u64 = 1;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--only" => only = it.next().cloned(),
            "--rows" => n = it.next().unwrap().parse().unwrap(),
            "--listed" => listed_dir = it.next().cloned(),
            "--seed" => {
                let v = it.next().unwrap();
                seed = match v.strip_prefix("0x") {
                    Some(h) => u64::from_str_radix(h, 16).unwrap(),
                    None => v.parse().unwrap(),
                }
            }
            "--microcode" => microcode = it.next().cloned(),
            other => panic!("unknown option {other}"),
        }
    }
    let out = std::io::stdout();
    let mut out = out.lock();
    for (k, v) in hw::fingerprint(microcode.as_deref()) {
        writeln!(out, "# {k}\t{v}").unwrap();
    }
    writeln!(out, "# set_version\t{MAP_VERSION}").unwrap();
    writeln!(out, "# seed\t{seed}").unwrap();
    writeln!(
        out,
        "inst\tset\tcw\tchunk\trows\targ_digest\thw_digest\texact_equal\tintel_equal"
    )
    .unwrap();
    for shape in SHAPES {
        if only
            .as_deref()
            .is_some_and(|o| o != shape.name && o != shape.inst)
        {
            continue;
        }
        let i = hw::inst(shape.inst);
        for cw in [CW_RN, CW_RD, CW_RU] {
            let (mut total, mut exact_total, mut intel_total) = (0u64, 0u64, 0u64);
            let mut listed = String::new();
            let mut start = 0;
            while start < n {
                let end = (start + CHUNK).min(n);
                let mut args_text = String::from("dnacalc-x87-args/1\n");
                let mut hw_text = String::new();
                let (mut exact_eq, mut intel_eq) = (0u64, 0u64);
                for idx in start..end {
                    let (a, b) = shape.at(idx, seed);
                    let o = i.exec(&a, &b, cw);
                    let row = arg_row(i, cw, &a, &b);
                    args_text.push_str(&row);
                    args_text.push('\n');
                    hw_text.push_str(&answer_row(&o));
                    hw_text.push('\n');
                    let exact = model(Model::Exact, shape.inst, &a, &b, cw | 0x0300).unwrap();
                    let intel = model(Model::Intel, shape.inst, &a, &b, cw).unwrap();
                    exact_eq += (exact == o.r[0]) as u64;
                    intel_eq += (intel == o.r[0]) as u64;
                    if listed_dir.is_some() && intel != o.r[0] {
                        listed.push_str(&format!(
                            "{row}\t{}\t{}\t{}\n",
                            hex(&o.r[0]),
                            hex(&exact),
                            hex(&intel)
                        ));
                    }
                }
                let arg_digest = sha256_hex(args_text.as_bytes());
                let hw_digest = sha256_hex(
                    format!("dnacalc-x87-answers/1\n{arg_digest}\n{hw_text}").as_bytes(),
                );
                writeln!(
                    out,
                    "{}\t{}\t{cw:04x}\t{}\t{}\t{arg_digest}\t{hw_digest}\t{exact_eq}\t{intel_eq}",
                    shape.inst,
                    shape.name,
                    start / CHUNK,
                    end - start
                )
                .unwrap();
                total += end - start;
                exact_total += exact_eq;
                intel_total += intel_eq;
                start = end;
            }
            writeln!(
                out,
                "# {} {} {cw:04x}: rows {total}, exact rounding equal {exact_total}, Intel model equal {intel_total}",
                shape.inst, shape.name
            )
            .unwrap();
            if let Some(dir) = &listed_dir {
                std::fs::create_dir_all(dir).unwrap();
                let path = format!("{dir}/{}.{}.{cw:04x}.tsv", shape.inst, shape.name);
                std::fs::write(path, listed).unwrap();
            }
        }
    }
}

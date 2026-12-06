//! The interval probe (dc-r5jsp; docs/x87-atlas/PLAN.md, section 1 item 3 and section 5.3).
//!
//! One operand runs under round-down, round-to-nearest and round-up. If the instruction forms one
//! internal value `v` and rounds it once under the rounding control, round-down and round-up give
//! the 64-bit floor and ceiling of `v`, and round-to-nearest says which half of that unit `v` lies
//! in. Against the exact value `E` (the software x87's 128-bit value, `soft87::Exact128`) a row
//! then bounds the internal error `|v| - |E|` to an interval half a unit wide (a point where the
//! three agree). The error is taken on magnitudes, so a cut toward zero is a negative error for
//! either sign of the result. Units here are 2^-64 of the unit in the last place of `E` (`ulp`),
//! printed as ulps.
//!
//! A walk is 4,096 consecutive significands. If one smooth error explains a walk, its rows'
//! intervals intersect and the intersection locates the error to about 1/4096 ulp. If they do
//! not, two numbers say how far the walk is from one error: the narrowest window of errors that
//! meets every row's interval (`window`), and the fewest rows to drop so the rest intersect
//! (`drop`).

use crate::counter::Counter;
use crate::hw::{self, Inst};
use crate::sha256::sha256_hex;
use crate::soft87::{self, Exact128, Ext80};
use crate::{CW_RD, CW_RN, CW_RU, Model, ext, hex, model, parts, raw};
use std::io::Write;

/// Version of the deep walk sets: a change of placement is a new name.
/// Version 2: FPATAN and FPTAN walks step by `WIDE_STRIDE` (version 1 stepped by one unit and
/// located their errors only to half an ulp).
pub const DEEP_VERSION: &str = "x87-deep/2";

/// The step of a strided walk, in units of the operand's last place: 4,096 steps span 2^32
/// units, 2^-31 of the operand. On consecutive operands atan x and tan x of a small x keep their
/// place inside the unit of the result (the cubic term moves by about x^2 units a step), so a
/// walk of 4,096 consecutive operands bounds their error only to half an ulp; at this stride the
/// place moves by x^2 * 2^20 units a step, while a smooth error stays put over 2^-31 of x.
pub const WIDE_STRIDE: u64 = 1 << 20;

/// Rows per walk.
pub const STEPS: u64 = 4096;

/// One unit of `ulp` in the units of an offset.
const ULP: f64 = 18_446_744_073_709_551_616.0; // 2^64

/// The exact value of an instruction the software x87 forms in 128 bits.
pub fn exact(name: &str, a: &Ext80, b: &Ext80) -> Option<Exact128> {
    match name {
        "F2XM1" => soft87::exact_f2xm1(b),
        "FYL2X" => soft87::exact_fyl2x(a, b),
        "FYL2XP1" => soft87::exact_fyl2xp1(a, b),
        "FPATAN" => soft87::exact_fpatan(a, b),
        "FPTAN" => soft87::exact_tan(b),
        "FSIN" => soft87::exact_sin(b),
        "FCOS" => soft87::exact_cos(b),
        _ => None,
    }
}

/// `|r| - |E|` in units of 2^-64 ulp of `E`, for a normal `r` of `E`'s sign within a few units
/// of it.
pub fn offset(r: &Ext80, e: &Exact128) -> Option<i128> {
    let (se, sig) = parts(r);
    let biased = (se & 0x7fff) as i32;
    if biased == 0 || biased == 0x7fff || sig >> 63 == 0 || (se >> 15 == 1) != e.neg {
        return None;
    }
    // |r| = sig * 2^(er - 63) = sig * 2^(d + 64) units, d = er - E.exp.
    let d = biased - 16383 - e.exp;
    if !(-64..=1).contains(&d) {
        return None;
    }
    let rmag = (sig as u128).wrapping_shl((d + 64) as u32);
    let emag = (e.floor as u128) << 64 | e.tail as u128;
    // Exact modulo 2^128, and the true difference is far below 2^127.
    Some(rmag.wrapping_sub(emag) as i128)
}

/// The next value of larger magnitude of a finite normal value.
fn next_away(x: &Ext80) -> Ext80 {
    let (se, sig) = parts(x);
    if sig == u64::MAX {
        raw(se + 1, 1 << 63)
    } else {
        raw(se, sig + 1)
    }
}

/// What one operand gives under the three control words.
#[derive(Clone, Copy)]
pub struct Probe {
    pub rn: Ext80,
    pub rd: Ext80,
    pub ru: Ext80,
    pub sw: [u16; 3],
    pub exact: Exact128,
    /// The interval of `|v| - |E|` (offset units), or `None` when the three results are not one
    /// internal value rounded three ways (RD <= RN <= RU, at most one unit apart, RN on one end).
    pub interval: Option<(i128, i128)>,
    /// C1 under RN does not report the rounding the three results show.
    pub c1_odd: bool,
}

pub fn probe(i: &Inst, a: &Ext80, b: &Ext80) -> Option<Probe> {
    let e = exact(i.name, a, b)?;
    let on = i.exec(a, b, CW_RN);
    let od = i.exec(a, b, CW_RD);
    let ou = i.exec(a, b, CW_RU);
    let (rn, rd, ru) = (on.r[0], od.r[0], ou.r[0]);
    // By magnitude: the end nearer zero and the end farther from it.
    let (near, away) = if e.neg { (ru, rd) } else { (rd, ru) };
    // The internal values (offset units) the three results allow, ends exact: strictly
    // between the two 64-bit values (where RD and RU differ), and the midpoint itself only on
    // the side ties-to-even takes.
    let interval = (|| {
        let (lo, n, hi) = (offset(&near, &e)?, offset(&rn, &e)?, offset(&away, &e)?);
        if near == away {
            return (rn == near).then_some((lo, lo));
        }
        if next_away(&near) != away || !(lo <= n && n <= hi) {
            return None;
        }
        let mid = (lo + hi) / 2;
        let even = |r: &Ext80| parts(r).1 & 1 == 0;
        if rn == near {
            Some((lo + 1, if even(&near) { mid } else { mid - 1 }))
        } else if rn == away {
            Some((if even(&away) { mid } else { mid + 1 }, hi - 1))
        } else {
            None
        }
    })();
    // C1 is set when the magnitude was rounded up: RN at the end farther from zero.
    let c1 = on.sw & 0x0200 != 0;
    let c1_odd = rd != ru && c1 != (rn == away);
    Some(Probe {
        rn,
        rd,
        ru,
        sw: [on.sw, od.sw, ou.sw],
        exact: e,
        interval,
        c1_odd,
    })
}

/// The internal value a probe's intervals are read as.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The internal value itself: the interval is `|v| - |E|`.
    Direct,
    /// `v` is `|E| + delta` cut toward zero to `64 + c` bits at `E`'s exponent: the interval is
    /// the set of `delta` that gives a `v` inside the row's interval.
    Cut(u32),
    /// As `Cut`, rounded to nearest at `64 + c` bits.
    Near(u32),
}

/// A probe's interval read under `form` (offset units).
pub fn read_as(p: &Probe, form: Form) -> Option<(i128, i128)> {
    let (lo, hi) = p.interval?;
    let (c, near) = match form {
        Form::Direct => return Some((lo, hi)),
        Form::Cut(c) => (c, false),
        Form::Near(c) => (c, true),
    };
    let step = 1i128 << (64 - c);
    // Grid points of the internal width, as offsets from |E|: -r + k * step.
    let r = (p.exact.tail as i128) & (step - 1);
    let k_min = (lo + r + step - 1).div_euclid(step);
    let k_max = (hi + r).div_euclid(step);
    if k_min > k_max {
        return None;
    }
    let (g_lo, g_hi) = (-r + k_min * step, -r + k_max * step);
    // |E| + delta is cut to grid point g when delta lies in [g, g + step), rounded to it (ties
    // aside) when it lies in [g - step/2, g + step/2).
    Some(if near {
        (g_lo - step / 2, g_hi + step / 2)
    } else {
        (g_lo, g_hi + step - 1)
    })
}

/// What a set of rows says about one smooth error.
#[derive(Default)]
pub struct Summary {
    pub rows: u64,
    pub consistent: u64,
    pub c1_odd: u64,
    pub exact_equal: u64,
    pub model_equal: u64,
    pub max_lo: Option<i128>,
    pub min_hi: Option<i128>,
    pub intervals: Vec<(i128, i128)>,
}

impl Summary {
    pub fn add(&mut self, p: &Probe, model_rn: Option<Ext80>, form: Form) {
        self.rows += 1;
        self.c1_odd += p.c1_odd as u64;
        self.exact_equal += (p.exact.round(CW_RN) == p.rn) as u64;
        self.model_equal += (model_rn == Some(p.rn)) as u64;
        if let Some((lo, hi)) = read_as(p, form) {
            self.consistent += 1;
            self.max_lo = Some(self.max_lo.map_or(lo, |m| m.max(lo)));
            self.min_hi = Some(self.min_hi.map_or(hi, |m| m.min(hi)));
            self.intervals.push((lo, hi));
        }
    }

    /// The fewest consistent rows to drop so the rest share a point: a sweep over the closed
    /// intervals' ends.
    pub fn drop(&self) -> u64 {
        let mut ends: Vec<(i128, i32)> = Vec::with_capacity(2 * self.intervals.len());
        for &(lo, hi) in &self.intervals {
            ends.push((lo, -1)); // opens first at a shared value: closed intervals
            ends.push((hi, 1));
        }
        ends.sort_unstable();
        let (mut open, mut most) = (0i64, 0i64);
        for (_, kind) in ends {
            open -= kind as i64;
            most = most.max(open);
        }
        self.intervals.len() as u64 - most as u64
    }

    /// TAB-separated: rows, consistent, c1_odd, exact_equal, model_equal, smooth, err_lo, err_hi,
    /// window, drop (errors in ulps; for a smooth walk the intersection, else the narrowest
    /// window `[min_hi, max_lo]` that meets every interval).
    pub fn columns(&self) -> String {
        let (smooth, lo, hi, window, drop) = match (self.max_lo, self.min_hi) {
            (Some(lo), Some(hi)) if lo <= hi => ("yes", lo, hi, 0, 0),
            (Some(lo), Some(hi)) => ("no", hi, lo, lo - hi, self.drop()),
            _ => {
                return format!(
                    "{}\t{}\t{}\t{}\t{}\t-\t-\t-\t-\t-",
                    self.rows, self.consistent, self.c1_odd, self.exact_equal, self.model_equal
                );
            }
        };
        format!(
            "{}\t{}\t{}\t{}\t{}\t{smooth}\t{:.6}\t{:.6}\t{:.6}\t{drop}",
            self.rows,
            self.consistent,
            self.c1_odd,
            self.exact_equal,
            self.model_equal,
            lo as f64 / ULP,
            hi as f64 / ULP,
            window as f64 / ULP,
        )
    }
}

/// One walk: `STEPS` significands `stride` apart from `start` in operand `b` (ST(0)), or in `a`
/// when `vary_a`; the other operand fixed.
#[derive(Clone, Copy)]
pub struct Walk {
    pub start: Ext80,
    pub fixed: Ext80,
    pub vary_a: bool,
    pub stride: u64,
}

impl Walk {
    pub fn at(&self, k: u64) -> (Ext80, Ext80) {
        let (se, sig) = parts(&self.start);
        let v = raw(se, sig + k * self.stride);
        if self.vary_a {
            (v, self.fixed)
        } else {
            (self.fixed, v)
        }
    }
}

fn one() -> Ext80 {
    ext(false, 0, 1 << 63)
}

/// A walk start in the binade `2^e` (sign `neg`), at slice `pos` of `slices` of the significands
/// from 2^63 to `top`, a counter-drawn offset inside the slice; it stays inside the slice.
fn placed(
    batch: &str,
    w: u64,
    (neg, e): (bool, i32),
    (pos, slices, top): (u64, u64, u64),
    stride: u64,
) -> Ext80 {
    let width = (top - (1 << 63)) / slices;
    let room = width - STEPS * stride;
    let r = Counter::new(batch, "start", 1, "").word(w) % room;
    ext(neg, e, (1 << 63) + pos * width + r)
}

/// The 256 walks of an instruction (set version `DEEP_VERSION`).
pub fn walks(inst: &str) -> Vec<Walk> {
    let batch = format!("x87/{inst}/deep-walk");
    let mut out = Vec::with_capacity(256);
    match inst {
        // F2XM1 on [-1/2, 1/2] (Excel's EXP and power chains), FPATAN as ATAN calls it
        // (FPATAN(x, 1), |x| < 1) and FPTAN on [-pi/4, pi/4]: 16 binades below 1/2, 1 or pi/4,
        // 8 slices of each, both signs.
        "F2XM1" | "FPATAN" | "FPTAN" => {
            for w in 0..256u64 {
                let neg = w & 1 == 1;
                let k = (w >> 1) % 16;
                let pos = w >> 5;
                let (e, top) = match inst {
                    "F2XM1" => (-2 - k as i32, u64::MAX),
                    "FPATAN" => (-1 - k as i32, u64::MAX),
                    // The binade [1/2, 1) only up to pi/4.
                    _ if k == 0 => (-1, 0xc90f_daa2_2168_c234),
                    _ => (-1 - k as i32, u64::MAX),
                };
                let stride = if inst == "F2XM1" { 1 } else { WIDE_STRIDE };
                let start = placed(&batch, w, (neg, e), (pos, 8, top), stride);
                out.push(Walk {
                    start,
                    fixed: one(),
                    vary_a: inst == "FPATAN",
                    stride,
                });
            }
        }
        // FYL2X with y = 1 (log2 itself): 128 walks over 8 binades (2^-4 to 2^4) in 16 slices,
        // then 128 walks from 1 + 2^-j and 1 - 2^-j, j = 1..64 (x close to 1, where the
        // logarithm is small; the last walks on each side are consecutive blocks).
        "FYL2X" => {
            for w in 0..128u64 {
                let e = -4 + (w % 8) as i32;
                let start = placed(&batch, w, (false, e), (w / 8, 16, u64::MAX), 1);
                out.push(Walk {
                    start,
                    fixed: one(),
                    vary_a: false,
                    stride: 1,
                });
            }
            for j in 1..=64u32 {
                // Above 1: from 1 + 2^-j upward (for j = 64, the block after j = 63's).
                let above = (1u64 << 63)
                    + match j {
                        64 => 2 * STEPS,
                        _ => (1u64 << 63) >> j,
                    };
                // Below 1, in the binade [1/2, 1): from 1 - 2^-j upward while the walk fits
                // under 1; from j = 53 on, consecutive blocks downward from the last one.
                let below = if j <= 52 {
                    (u64::MAX - (u64::MAX >> j)).min(u64::MAX - (STEPS - 1))
                } else {
                    u64::MAX - (STEPS - 1) - (j as u64 - 52) * STEPS
                };
                out.push(Walk {
                    start: ext(false, 0, above),
                    fixed: one(),
                    vary_a: false,
                    stride: 1,
                });
                out.push(Walk {
                    start: ext(false, -1, below),
                    fixed: one(),
                    vary_a: false,
                    stride: 1,
                });
            }
        }
        _ => panic!("no deep walks for {inst}"),
    }
    out
}

/// The software model scored beside the hardware in the table: Intel's on this host class.
fn model_rn(name: &str, a: &Ext80, b: &Ext80) -> Option<Ext80> {
    model(Model::Intel, name, a, b, CW_RN)
}

/// For FYL2X, the internal error of the Intel model (log2 x cut toward zero to 67 bits, times
/// y exactly) in ulps of the exact value: `-|y| * (log2 x - cut)`.
fn fyl2x_cut67_error(y: &Ext80, x: &Ext80, e: &Exact128) -> Option<f64> {
    let l = soft87::exact_fyl2x(&one(), x)?;
    if l.exact {
        return Some(0.0);
    }
    let (yse, ysig) = parts(y);
    let ey = (yse & 0x7fff) as i32 - 16383;
    let cut = (l.tail & ((1 << 61) - 1)) as f64; // the bits below 67, in units of 2^-127 * 2^l.exp
    Some(-cut * ysig as f64 * 2f64.powi(l.exp + ey - e.exp - 127))
}

/// One probe row: `a b rn rd ru sw_rn sw_rd sw_ru exact err_lo err_hi model cut67`.
pub fn row_text(name: &str, a: &Ext80, b: &Ext80, p: &Probe, m: Option<Ext80>) -> String {
    let e = &p.exact;
    let (lo, hi) = match p.interval {
        Some((lo, hi)) => (
            format!("{:.6}", lo as f64 / ULP),
            format!("{:.6}", hi as f64 / ULP),
        ),
        None => ("-".into(), "-".into()),
    };
    let moff = m
        .and_then(|m| offset(&m, e))
        .map_or("-".into(), |o| format!("{:.6}", o as f64 / ULP));
    let cut = if name == "FYL2X" {
        fyl2x_cut67_error(a, b, &p.exact)
    } else {
        None
    };
    let cut = cut.map_or("-".into(), |c| format!("{c:.6}"));
    let model_equal = m.map_or("-", |m| if m == p.rn { "1" } else { "0" });
    format!(
        "{}\t{}\t{}\t{}\t{}\t{:04x}\t{:04x}\t{:04x}\t{}{:04x}.{:016x}.{:016x}{}\t{lo}\t{hi}\t{moff}\t{cut}\t{model_equal}",
        hex(a),
        hex(b),
        hex(&p.rn),
        hex(&p.rd),
        hex(&p.ru),
        p.sw[0],
        p.sw[1],
        p.sw[2],
        if e.neg { "-" } else { "+" },
        (e.exp + 16383) as u16,
        e.floor,
        e.tail,
        if e.exact { "!" } else { "" },
    )
}

pub const ROW_HEADER: &str =
    "a\tb\trn\trd\tru\tsw_rn\tsw_rd\tsw_ru\texact\terr_lo\terr_hi\tintel_model_rn_offset\tfyl2x_cut67_error\tintel_rn_equal";

/// `deep [--only INST] [--walks N] [--rows DIR] [--microcode HEX]`: the per-walk table of the four.
pub fn run(args: &[String]) {
    let mut only: Option<String> = None;
    let mut microcode: Option<String> = None;
    let mut limit = 256usize;
    let mut rows_dir: Option<String> = None;
    let mut form = Form::Direct;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--only" => only = it.next().cloned(),
            "--walks" => limit = it.next().unwrap().parse().unwrap(),
            "--rows" => rows_dir = it.next().cloned(),
            "--cut" => form = Form::Cut(it.next().unwrap().parse().unwrap()),
            "--near" => form = Form::Near(it.next().unwrap().parse().unwrap()),
            "--microcode" => microcode = it.next().cloned(),
            other => panic!("unknown option {other}"),
        }
    }
    let out = std::io::stdout();
    let mut out = out.lock();
    for (k, v) in hw::fingerprint(microcode.as_deref()) {
        writeln!(out, "# {k}\t{v}").unwrap();
    }
    writeln!(out, "# set_version\t{DEEP_VERSION}").unwrap();
    match form {
        Form::Direct => {}
        Form::Cut(c) | Form::Near(c) => writeln!(
            out,
            "# read_as\tinternal value = |exact| + delta, {} at {} bits; err_lo, err_hi, window are delta in ulps",
            if form == Form::Cut(c) { "cut toward zero" } else { "rounded to nearest" },
            64 + c
        )
        .unwrap(),
    }
    writeln!(
        out,
        "# units\terrors are |internal value| - |exact value| in ulps of the exact value; columns per walk: rows, rows one internal value explains, rows whose C1 under RN contradicts the three results, rows where the hardware's RN equals the exact rounding, rows where the Intel model's RN equals it"
    )
    .unwrap();
    writeln!(
        out,
        "inst\twalk\tstart_a\tstart_b\tanswer_digest\trows\tconsistent\tc1_odd\texact_equal\tintel_equal\tsmooth\terr_lo\terr_hi\twindow\tdrop"
    )
    .unwrap();
    for name in ["F2XM1", "FYL2X", "FPATAN", "FPTAN"] {
        if only.as_deref().is_some_and(|o| o != name) {
            continue;
        }
        let i = hw::inst(name);
        let mut all = Summary::default();
        for (w, walk) in walks(name).iter().enumerate().take(limit) {
            let mut s = Summary::default();
            let mut answers = String::from("dnacalc-x87-deep-answers/1\n");
            let mut rows = String::new();
            for k in 0..STEPS {
                let (a, b) = walk.at(k);
                let p = probe(i, &a, &b).expect("a walk operand has an exact value");
                answers.push_str(&format!(
                    "{}\t{}\t{}\t{:04x}\t{:04x}\t{:04x}\n",
                    hex(&p.rn),
                    hex(&p.rd),
                    hex(&p.ru),
                    p.sw[0],
                    p.sw[1],
                    p.sw[2]
                ));
                let m = model_rn(name, &a, &b);
                s.add(&p, m, form);
                all.add(&p, m, form);
                if rows_dir.is_some() {
                    rows.push_str(&row_text(name, &a, &b, &p, m));
                    rows.push('\n');
                }
            }
            let (a0, b0) = walk.at(0);
            writeln!(
                out,
                "{name}\t{w}\t{}\t{}\t{}\t{}",
                hex(&a0),
                hex(&b0),
                &sha256_hex(answers.as_bytes())[..16],
                s.columns()
            )
            .unwrap();
            if let Some(dir) = &rows_dir {
                std::fs::create_dir_all(dir).unwrap();
                let path = format!("{dir}/{name}.{w:03}.tsv");
                std::fs::write(path, format!("{ROW_HEADER}\n{rows}")).unwrap();
            }
        }
        let c = all.columns();
        let cols: Vec<&str> = c.split('\t').collect();
        writeln!(
            out,
            "# {name} all walks: rows {}, consistent {}, c1_odd {}, exact_equal {}, intel_equal {}",
            cols[0], cols[1], cols[2], cols[3], cols[4]
        )
        .unwrap();
    }
}

/// `intervals <rows.tsv>`: each argument row (`INST cw a b`, further columns ignored) probed
/// under the three control words, one `row_text` line per row.
pub fn intervals(path: &str) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    println!("inst\t{ROW_HEADER}");
    for line in text.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 4 || cols[0] == "inst" || line.starts_with('#') {
            continue;
        }
        let i = hw::inst(cols[0]);
        let a = if cols[2] == "-" {
            one()
        } else {
            crate::unhex(cols[2])
        };
        let b = crate::unhex(cols[3]);
        match probe(i, &a, &b) {
            Some(p) => println!(
                "{}\t{}",
                i.name,
                row_text(i.name, &a, &b, &p, model_rn(i.name, &a, &b))
            ),
            None => println!("{}\t{}\t{}\tno exact value", i.name, hex(&a), hex(&b)),
        }
    }
}

/// `exact`: reads `INST a b` lines (`a` may be `-`) on standard input and prints the exported
/// exact value of each (`INST a b neg exp exact floor tail`), for the error bound's independent
/// check.
pub fn exact_cmd() {
    let text = std::io::read_to_string(std::io::stdin()).unwrap();
    for line in text.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let a = if cols[1] == "-" {
            one()
        } else {
            crate::unhex(cols[1])
        };
        let b = crate::unhex(cols[2]);
        match exact(cols[0], &a, &b) {
            Some(e) => println!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{:016x}\t{:016x}",
                cols[0],
                cols[1],
                cols[2],
                e.neg as u8,
                e.exp,
                e.exact as u8,
                e.floor,
                e.tail
            ),
            None => println!("{}\t{}\t{}\t-", cols[0], cols[1], cols[2]),
        }
    }
}

/// `scan <INST> <a|-> <from> <to> <walks> <steps>`: `walks` short walks of `steps` consecutive
/// significands of `b`, their starts spread evenly from `from` to `to` (both 20 hex digits, same
/// sign and exponent), `a` fixed (`-` for 1.0). One line per walk: the start, the error window of
/// its rows (`|v| - |E|` in ulps: the intersection when one error explains the walk, else the
/// narrowest window), the fewest rows to drop, and the rows on which the Intel model's RN result
/// is the hardware's. Where a table-driven reduction changes interval, the window jumps.
pub fn scan(args: &[String]) {
    let i = hw::inst(&args[0]);
    let a = if args[1] == "-" {
        one()
    } else {
        crate::unhex(&args[1])
    };
    let (from, to) = (crate::unhex(&args[2]), crate::unhex(&args[3]));
    let (walks, steps): (u64, u64) = (args[4].parse().unwrap(), args[5].parse().unwrap());
    let ((se, s0), (se1, s1)) = (parts(&from), parts(&to));
    assert!(se == se1 && s1 > s0 && walks > 1, "from and to share sign and exponent, from < to");
    let gap = (s1 - s0) / (walks - 1);
    println!("start\tsmooth\terr_lo\terr_hi\twindow\tdrop\tintel_equal\trows");
    for w in 0..walks {
        let start = raw(se, s0 + w * gap);
        let walk = Walk {
            start,
            fixed: a,
            vary_a: false,
            stride: 1,
        };
        let mut s = Summary::default();
        for k in 0..steps {
            let (a, b) = walk.at(k);
            if let Some(p) = probe(i, &a, &b) {
                s.add(&p, model_rn(i.name, &a, &b), Form::Direct);
            }
        }
        let c = s.columns();
        let cols: Vec<&str> = c.split('\t').collect();
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            hex(&start),
            cols[5],
            cols[6],
            cols[7],
            cols[8],
            cols[9],
            cols[4],
            cols[0]
        );
    }
}

//! What this machine, its compiler and its operating system give, for comparing machines without Excel
//! (docs/plan/MAC_PLAN.md, section 4; tools/mac-numerics).
//!
//! - `machine-probe same`: in any order, a line for each block of answers that must be the same on every machine: the operations with one
//!   right answer (fused multiply-add, remainder, rounding to whole numbers), powers of ten, text of numbers and back,
//!   and CalcFunc's own functions as Intel and as AMD. A line holds the block's name, its number of answers and a digest.
//!   Where another way to the right answer exists, both are compared here and a difference is written out.
//! - `machine-probe block NAME`: the answers of one block, to see which one differs.
//! - `machine-probe system`: the answers of the system's own mathematics library, which differ between systems.
//! - `machine-probe library FILE`: its answers to the questions of `tools/mac-numerics/aimed.py`.
//! - `machine-probe excel-for-mac FILE`: which ways to calculate ASIN, ACOS and ACOTH with this system's library give the
//!   answers of Excel for Mac (`tools/mac-batch/excel-for-mac.tsv`).

use calc_value::SameBits as _;
use calc_func::value::{CalcValue, NumericMode};
use calc_func::{EvalServices, FunctionCallScratch, Notation, PreparedArguments, Processor};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// A number with its power of two from `low` to `high`, some with few digits.
    fn number(&mut self, low: i64, high: i64) -> f64 {
        let power = (low + self.below((high - low + 1) as u64) as i64 + 1023).clamp(0, 2046) as u64;
        let mut digits = self.next() >> 12;
        match self.below(4) {
            0 => digits &= !0 << 40,
            1 => digits &= !0 << 20,
            _ => {}
        }
        f64::from_bits(power << 52 | digits)
    }
    fn signed(&mut self, low: i64, high: i64) -> f64 {
        let x = self.number(low, high);
        if self.next() & 1 == 1 { -x } else { x }
    }
    /// Any finite number, the smallest ones too.
    fn any(&mut self) -> f64 {
        self.signed(-1023, 1023)
    }
    /// A price, rate or count people have.
    fn everyday(&mut self) -> f64 {
        let places = [1.0, 10.0, 100.0, 1000.0, 10000.0][self.below(5) as usize];
        self.below(1_000_000) as f64 / places
    }
}

/// FNV-1a over the bytes of the answers.
struct Block<'a> {
    name: String,
    count: u64,
    digest: u64,
    show: Option<&'a str>,
}

impl<'a> Block<'a> {
    fn new(name: impl Into<String>, show: Option<&'a str>) -> Self {
        Self { name: name.into(), count: 0, digest: 0xcbf2_9ce4_8422_2325, show }
    }
    fn bytes(&mut self, bytes: &[u8], question: impl FnOnce() -> String) {
        for byte in bytes {
            self.digest = (self.digest ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
        self.count += 1;
        if self.show == Some(self.name.as_str()) {
            println!("{}\t{}\t{}", self.name, question(), String::from_utf8_lossy(bytes));
        }
    }
    /// A NaN counts as one value: its sign is the processor's and reaches no cell.
    fn number(&mut self, value: f64, question: impl FnOnce() -> String) {
        let bits = if value.is_nan() { 0x7ff8_0000_0000_0000 } else { value.to_bits() };
        self.bytes(format!("{bits:016x}").as_bytes(), question);
    }
    fn end(self) {
        if self.show.is_none() {
            println!("{}\t{}\t{:016x}", self.name, self.count, self.digest);
        }
    }
}

fn hex(values: &[f64]) -> String {
    values.iter().map(|v| format!("{:016x}", v.to_bits())).collect::<Vec<_>>().join(" ")
}

const EXACT: usize = 2_000_000;

fn agree(name: &str, given: &[f64], one: f64, other: f64, wrong: &mut u64) {
    if one.to_bits() != other.to_bits() && !(one.is_nan() && other.is_nan()) {
        *wrong += 1;
        if *wrong <= 5 {
            println!("WRONG {name}\t{}\tthis machine {:016x}\tsoftware {:016x}", hex(given), one.to_bits(), other.to_bits());
        }
    }
}

/// The operations that have one right answer.
fn exact(show: Option<&str>) -> u64 {
    let mut wrong = 0;
    let mut r = Random(1);
    let mut fused = Block::new("fused multiply-add", show);
    let mut apart = Block::new("a*b+c", show);
    for i in 0..EXACT {
        let (a, b, c) = match i % 5 {
            // Close to -a*b, so that only the lost half of the product is left.
            0 => {
                let (a, b) = (r.signed(-60, 60), r.signed(-60, 60));
                (a, b, -(a * b))
            }
            1 => {
                let (a, b) = (r.signed(-60, 60), r.signed(-60, 60));
                (a, b, a * b * 2f64.powi(r.below(110) as i32 - 55))
            }
            // Around the smallest numbers.
            2 => (r.signed(-560, -480), r.signed(-560, -480), r.signed(-1023, -960)),
            3 => (r.any(), r.any(), r.any()),
            _ => (r.everyday(), r.everyday(), r.everyday()),
        };
        let given = [a, b, c];
        let one = black_box(a).mul_add(black_box(b), black_box(c));
        agree("fused multiply-add", &given, one, soft_fma(a, b, c), &mut wrong);
        fused.number(one, || hex(&given));
        apart.number(black_box(a) * black_box(b) + black_box(c), || hex(&given));
    }
    fused.end();
    apart.end();

    let mut remainder = Block::new("remainder", show);
    for i in 0..EXACT / 4 {
        let (a, b) = match i % 4 {
            0 => (r.any(), r.any()),
            1 => (r.signed(0, 60), r.signed(-10, 10)),
            2 => (r.signed(-1023, -1000), r.signed(-1023, -1010)),
            _ => (r.everyday(), r.everyday()),
        };
        let one = black_box(a) % black_box(b);
        agree("remainder", &[a, b], one, libm::fmod(a, b), &mut wrong);
        remainder.number(one, || hex(&[a, b]));
    }
    for (a, b) in [(-6.0, 3.0), (0.0, 3.0), (-0.0, 3.0), (1.0, 0.0), (f64::INFINITY, 1.0), (1.0, f64::INFINITY)] {
        remainder.number(black_box(a) % black_box(b), || hex(&[a, b]));
    }
    remainder.end();

    type One = fn(f64) -> f64;
    let whole: [(&str, One, One); 6] = [
        ("floor", f64::floor, libm::floor),
        ("ceiling", f64::ceil, libm::ceil),
        ("truncate", f64::trunc, libm::trunc),
        ("round", f64::round, libm::round),
        ("round to even", f64::round_ties_even, libm::rint),
        ("square root", f64::sqrt, libm::sqrt),
    ];
    for (name, of, other) in whole {
        let mut block = Block::new(name, show);
        for i in 0..EXACT / 4 {
            let x = match i % 4 {
                0 => r.signed(-3, 54),
                1 => r.below(1 << 20) as f64 + 0.5,
                2 => -(r.below(1 << 20) as f64 + 0.5).next_down(),
                _ => r.any(),
            };
            let one = of(black_box(x));
            agree(name, &[x], one, other(x), &mut wrong);
            block.number(one, || hex(&[x]));
        }
        for x in [0.0, -0.0, 0.5, -0.5, 0.5f64.next_down(), 4_503_599_627_370_497.5, f64::INFINITY] {
            block.number(of(black_box(x)), || hex(&[x]));
        }
        block.end();
    }

    // `f64::powi` leaves the last bits open, on Windows it is the C library's `pow`; `f64::max` leaves the sign of a zero
    // open. `SameBits` answers for both.
    for base in [2.0f64, 10.0, 100.0, 1000.0] {
        let mut exactly = Block::new(format!("whole powers of {base}, where the power is exact"), show);
        let mut others = Block::new(format!("whole powers of {base}, elsewhere"), show);
        for n in -400..=400 {
            let whole = match base as i64 {
                2 => (-1022..=1023).contains(&n),
                10 => (0..=22).contains(&n),
                100 => (0..=11).contains(&n),
                _ => (0..=7).contains(&n),
            };
            let one = black_box(base).whole_power(black_box(n));
            if whole {
                let digits = if base == 2.0 { libm::scalbn(1.0, n) } else { format!("1e{}", n * base.log10().round() as i32).parse().unwrap() };
                agree("whole_power", &[base, f64::from(n)], one, digits, &mut wrong);
            }
            if whole { &mut exactly } else { &mut others }.number(one, || format!("{base} {n}"));
        }
        exactly.end();
        others.end();
    }
    let mut squares = Block::new("squares and cubes", show);
    for _ in 0..EXACT / 4 {
        let x = r.signed(-300, 300);
        squares.number(black_box(x).whole_power(black_box(2)), || hex(&[x]));
        squares.number(black_box(x).whole_power(black_box(3)), || hex(&[x]));
    }
    squares.end();

    let zeros = Block::new("the smaller and larger of 0 and -0", show);
    let (plus, minus) = (black_box(0.0f64), black_box(-0.0f64));
    let mut zeros = zeros;
    for (a, b) in [(plus, minus), (minus, plus)] {
        zeros.number(a.larger(b), || format!("max {a:?} {b:?}"));
        zeros.number(a.smaller(b), || format!("min {a:?} {b:?}"));
        zeros.number(a.larger(b).smaller(b), || format!("between {a:?} {b:?}"));
        zeros.number([a, b].into_iter().fold(a, f64::larger), || format!("fold max {a:?} {b:?}"));
    }
    zeros.end();

    let mut casts = Block::new("to whole numbers", show);
    for i in 0..EXACT / 4 {
        let x = if i % 2 == 0 { r.signed(-2, 70) } else { r.any() };
        let x = black_box(x);
        let all = format!("{} {} {} {} {}", x as i32, x as u32, x as i64, x as u64, x as f32);
        casts.bytes(all.as_bytes(), || hex(&[x]));
    }
    casts.bytes(format!("{} {}", black_box(f64::NAN) as i32, black_box(f64::INFINITY) as u8).as_bytes(), || "NaN".into());
    casts.end();
    wrong
}

/// a*b+c rounded once, with whole numbers alone.
fn soft_fma(a: f64, b: f64, c: f64) -> f64 {
    let split = |x: f64| {
        let bits = x.to_bits();
        let power = (bits >> 52 & 0x7ff) as i32;
        let digits = bits & ((1 << 52) - 1);
        let (digits, power) = if power == 0 { (digits, -1074) } else { (digits | 1 << 52, power - 1075) };
        (x.is_sign_negative(), digits as u128, power)
    };
    let ((sa, ma, ea), (sb, mb, eb), (sc, mc, ec)) = (split(a), split(b), split(c));
    let (sp, mp, ep) = (sa != sb, ma * mb, ea + eb);
    if mp == 0 || mc == 0 {
        return a * b + c;
    }
    // Both as whole numbers over one power of two: 128 bits hold them with a bit for all that is lost below.
    let place = |m: u128, e: i32, low: i32| -> u128 {
        let shift = e - low;
        if shift >= 0 {
            m << shift
        } else if -shift >= 128 {
            u128::from(m != 0)
        } else {
            m >> -shift | u128::from(m & ((1 << -shift) - 1) != 0)
        }
    };
    let top = |m: u128, e: i32| 128 - m.leading_zeros() as i32 + e;
    let low = top(mp, ep).max(top(mc, ec)) - 126;
    let (p, q) = (place(mp, ep, low), place(mc, ec, low));
    let (sign, sum) = if sp == sc { (sp, p + q) } else if p >= q { (sp, p - q) } else { (sc, q - p) };
    if sum == 0 {
        return 0.0;
    }
    let bits = 128 - sum.leading_zeros() as i32;
    let drop = (bits - 53).max(-1074 - low);
    let (kept, half) = if drop <= 0 {
        (sum << -drop.max(-127), std::cmp::Ordering::Less)
    } else if drop >= 128 {
        (0, std::cmp::Ordering::Less)
    } else {
        (sum >> drop, (sum & ((1 << drop) - 1)).cmp(&(1 << (drop - 1))))
    };
    let kept = kept + u128::from(half == std::cmp::Ordering::Greater || half == std::cmp::Ordering::Equal && kept & 1 == 1);
    let value = libm::scalbn(kept as f64, low + drop);
    if sign { -value } else { value }
}

/// Numbers as text and back, dates in every calendar.
fn texts(show: Option<&str>, many: u64) {
    let mut r = Random(2);
    let mut printed = Block::new("a number's 17 digits and back", show);
    let mut general = Block::new("a number as General", show);
    let mut inspected = Block::new("a number's 15 digits", show);
    let profile = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
    let system = calc_func::locale::DateSystem::System1900;
    let codes = ["0.00", "#,##0.00", "0.000000000000000", "0.00E+00", "##0.0E+0", "0%", "# ?/?", "# ???/???", "# ?/16", "h:mm:ss.000", "[h]:mm:ss", "0.0,,"];
    let mut coded = Block::new("a number under twelve formats", show);
    let mut displayed = Block::new("a number rounded as it is shown", show);
    for i in 0..many {
        let x = match i % 4 {
            0 => r.any(),
            1 => r.signed(-30, 60),
            2 => -r.everyday(),
            _ => r.everyday() * r.everyday(),
        };
        let text = format!("{x:?}");
        let back: f64 = black_box(&text).parse().unwrap();
        assert_eq!(back.to_bits(), x.to_bits(), "{text}");
        printed.bytes(text.as_bytes(), || hex(&[x]));
        general.bytes(calc_func::general_format(&profile, x).as_bytes(), || hex(&[x]));
        if let Some(seen) = calc_func::inspect_number_text(x) {
            inspected.bytes(seen.text.as_bytes(), || hex(&[x]));
        }
        if i % 8 < 4 {
            let code = codes[r.below(codes.len() as u64) as usize];
            let text = calc_func::cell_text(&profile, system, &CalcValue::number(x), code);
            coded.bytes(format!("{text:?}").as_bytes(), || format!("{} {code}", hex(&[x])));
            displayed.number(calc_func::round_displayed_precision(x, code).unwrap_or(-1.0), || format!("{} {code}", hex(&[x])));
        }
    }
    printed.end();
    general.end();
    inspected.end();
    coded.end();
    displayed.end();
}

/// Dates in each calendar a format can name: every day Excel knows in the Persian one (22), which follows the sun, and
/// every thirteenth in the others, which calculate with whole numbers.
fn calendar(show: Option<&str>, calendar: usize) {
    let profile = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
    let code = format!("[$-{calendar:02X}0409]yyyy-mm-dd");
    let mut block = Block::new(format!("dates in calendar {calendar}"), show);
    for day in (1..=2_958_465).step_by(if calendar == 22 { 1 } else { 13 }) {
        let number = CalcValue::number(f64::from(day));
        let text = calc_func::cell_text(&profile, calc_func::locale::DateSystem::System1900, &number, &code);
        block.bytes(text.as_deref().unwrap_or("-").as_bytes(), || day.to_string());
    }
    block.end();
}

struct Given<'a>(&'a [f64]);

impl PreparedArguments for Given<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }
    fn argument(&mut self, index: usize) -> CalcValue {
        CalcValue::number(self.0[index])
    }
}

/// How the arguments of a function are drawn.
type Draw = fn(&mut Random) -> Vec<f64>;

fn unit(r: &mut Random) -> f64 {
    match r.below(3) {
        0 => r.number(-40, -1),
        1 => 1.0 - r.number(-40, -2),
        _ => (r.next() >> 11) as f64 / (1u64 << 53) as f64,
    }
}

const FUNCTIONS: [(&str, Draw); 62] = [
    ("LN", |r| vec![r.number(-1022, 1023)]),
    ("LOG10", |r| vec![r.number(-1022, 1023)]),
    ("LOG", |r| vec![r.number(-60, 60), r.number(-10, 10)]),
    ("EXP", |r| vec![r.signed(-40, 9)]),
    ("POWER", |r| vec![r.number(-20, 20), r.signed(-10, 6)]),
    ("SQRT", |r| vec![r.number(-1022, 1023)]),
    ("SIN", |r| vec![r.signed(-30, 27)]),
    ("COS", |r| vec![r.signed(-30, 27)]),
    ("TAN", |r| vec![r.signed(-30, 27)]),
    ("COT", |r| vec![r.signed(-30, 27)]),
    ("CSC", |r| vec![r.signed(-30, 27)]),
    ("SEC", |r| vec![r.signed(-30, 27)]),
    ("ATAN", |r| vec![r.signed(-40, 60)]),
    ("ATAN2", |r| vec![r.signed(-20, 20), r.signed(-20, 20)]),
    ("ASIN", |r| vec![unit(r)]),
    ("ACOS", |r| vec![-unit(r)]),
    ("ACOT", |r| vec![r.signed(-20, 20)]),
    ("SINH", |r| vec![r.signed(-30, 9)]),
    ("COSH", |r| vec![r.signed(-30, 9)]),
    ("TANH", |r| vec![r.signed(-30, 5)]),
    ("ASINH", |r| vec![r.signed(-30, 100)]),
    ("ACOSH", |r| vec![1.0 + r.number(-40, 40)]),
    ("ATANH", |r| vec![unit(r)]),
    ("ACOTH", |r| vec![1.0 + r.number(-40, 40)]),
    ("FISHERINV", |r| vec![r.signed(-20, 5)]),
    ("+", |r| vec![r.everyday(), r.number(-20, 20)]),
    ("*", |r| vec![r.everyday(), r.number(-20, 20)]),
    ("/", |r| vec![r.everyday(), r.number(-20, 20)]),
    ("^", |r| vec![r.number(-5, 5), r.signed(-5, 6)]),
    ("SUM", |r| (0..7).map(|_| r.signed(-20, 20)).collect()),
    ("PRODUCT", |r| (0..5).map(|_| r.signed(-20, 20)).collect()),
    ("AVERAGE", |r| (0..7).map(|_| r.everyday()).collect()),
    ("SUMSQ", |r| (0..5).map(|_| r.signed(-20, 20)).collect()),
    ("STDEV.S", |r| (0..6).map(|_| r.everyday()).collect()),
    ("VAR.P", |r| (0..6).map(|_| r.everyday()).collect()),
    ("SKEW", |r| (0..6).map(|_| r.everyday()).collect()),
    ("GEOMEAN", |r| (0..5).map(|_| r.everyday() + 0.5).collect()),
    ("MOD", |r| vec![r.signed(-10, 40), r.signed(-10, 10)]),
    ("ROUND", |r| vec![r.signed(-10, 40), r.below(12) as f64 - 3.0]),
    ("MROUND", |r| vec![r.number(-5, 20), r.number(-5, 5)]),
    ("CEILING.MATH", |r| vec![r.signed(-5, 20), r.number(-5, 5)]),
    ("PMT", |r| vec![r.number(-12, -2), 1.0 + r.below(480) as f64, r.everyday()]),
    ("PV", |r| vec![r.number(-12, -2), 1.0 + r.below(480) as f64, r.everyday()]),
    ("FV", |r| vec![r.number(-12, -2), 1.0 + r.below(480) as f64, r.everyday()]),
    ("NPER", |r| vec![r.number(-12, -2), -1.0 - r.everyday(), r.everyday()]),
    ("RATE", |r| vec![1.0 + r.below(480) as f64, -1.0 - r.below(900) as f64, 1000.0 + r.below(100_000) as f64]),
    ("IPMT", |r| vec![r.number(-12, -2), 1.0 + r.below(12) as f64, 12.0 + r.below(400) as f64, r.everyday()]),
    ("EFFECT", |r| vec![r.number(-12, 0), 1.0 + r.below(365) as f64]),
    ("NORM.S.DIST", |r| vec![r.signed(-20, 5), 1.0]),
    ("NORM.S.INV", |r| vec![unit(r)]),
    ("GAMMALN", |r| vec![r.number(-20, 60)]),
    ("GAMMA", |r| vec![r.signed(-20, 7)]),
    ("ERF", |r| vec![r.signed(-20, 4)]),
    ("ERFC", |r| vec![r.signed(-20, 4)]),
    ("T.DIST.2T", |r| vec![r.number(-10, 5), 1.0 + r.below(200) as f64]),
    ("T.INV.2T", |r| vec![unit(r), 1.0 + r.below(200) as f64]),
    ("CHISQ.DIST.RT", |r| vec![r.number(-10, 8), 1.0 + r.below(200) as f64]),
    ("F.DIST.RT", |r| vec![r.number(-6, 6), 1.0 + r.below(60) as f64, 1.0 + r.below(60) as f64]),
    ("GAMMA.DIST", |r| vec![r.number(-6, 6), r.number(-6, 6), r.number(-4, 4), 1.0]),
    ("BETA.DIST", |r| vec![unit(r), r.number(-4, 8), r.number(-4, 8), 1.0]),
    ("BINOM.DIST", |r| vec![r.below(100) as f64, 100.0, unit(r), (r.below(2)) as f64]),
    ("POISSON.DIST", |r| vec![r.below(200) as f64, r.number(-6, 7), (r.below(2)) as f64]),
];

/// The answers a block of a function has, so that a difference is found among few.
const PART: u64 = 5_000;

fn function(show: Option<&str>, n: usize, many: u64, seed: u64) {
    let modes = [("Intel", Processor::Intel), ("AMD", Processor::Amd)];
    let (name, draw) = &FUNCTIONS[n];
    {
        let target = calc_func::catalogue()
            .resolve_surface(Notation::Call, name)
            .or_else(|_| calc_func::catalogue().resolve_surface(Notation::Infix, name))
            .unwrap_or_else(|_| panic!("{name}"));
        for (maker, processor) in &modes {
            let mode: NumericMode = processor.numeric_mode().unwrap();
            let mut r = Random(seed << 20 | n as u64);
            let mut scratch = FunctionCallScratch::new();
            for part in 0..many.div_ceil(PART) {
                let mut block = Block::new(format!("{name} as {maker}, part {part}"), show);
                if show.is_some_and(|wanted| wanted != block.name) {
                    (0..PART).for_each(|_| drop(draw(&mut r)));
                    continue;
                }
                for _ in 0..PART {
                    let given = draw(&mut r);
                    let answer = calc_func::invoke(target, &mut Given(&given), &mut EvalServices::new(&mode), &mut scratch);
                    let text = match answer.as_ref().ok().and_then(CalcValue::as_number) {
                        Some(number) => format!("{:016x}", number.to_bits()),
                        None => format!("{answer:?}"),
                    };
                    block.bytes(text.as_bytes(), || hex(&given));
                }
                block.end();
            }
        }
    }
}

unsafe extern "C" {
    fn tgamma(x: f64) -> f64;
    fn lgamma(x: f64) -> f64;
    fn erf(x: f64) -> f64;
    fn erfc(x: f64) -> f64;
}

/// The system's mathematics library. Nothing of it may reach a cell; this is how its answers are gathered.
fn system() {
    type One = fn(f64) -> f64;
    type Two = fn(f64, f64) -> f64;
    const COUNT: usize = 40_000;
    let one: [(&str, One, Draw); 24] = [
        ("sin", f64::sin, |r| vec![r.signed(-20, 30)]),
        ("cos", f64::cos, |r| vec![r.signed(-20, 30)]),
        ("tan", f64::tan, |r| vec![r.signed(-20, 30)]),
        ("asin", f64::asin, |r| vec![unit(r)]),
        ("acos", f64::acos, |r| vec![-unit(r)]),
        ("atan", f64::atan, |r| vec![r.signed(-20, 20)]),
        ("sinh", f64::sinh, |r| vec![r.signed(-20, 9)]),
        ("cosh", f64::cosh, |r| vec![r.signed(-20, 9)]),
        ("tanh", f64::tanh, |r| vec![r.signed(-20, 5)]),
        ("asinh by the C library", |x| unsafe { c_asinh(x) }, |r| vec![r.signed(-20, 60)]),
        ("acosh by the C library", |x| unsafe { c_acosh(x) }, |r| vec![1.0 + r.number(-20, 60)]),
        ("atanh by the C library", |x| unsafe { c_atanh(x) }, |r| vec![unit(r)]),
        ("exp", f64::exp, |r| vec![r.signed(-20, 9)]),
        ("exp2", f64::exp2, |r| vec![r.signed(-20, 9)]),
        ("expm1", f64::exp_m1, |r| vec![r.signed(-20, 9)]),
        ("log", f64::ln, |r| vec![r.number(-1000, 1000)]),
        ("log near 1", f64::ln, |r| vec![1.0 + r.signed(-30, -2)]),
        ("log2", f64::log2, |r| vec![r.number(-1000, 1000)]),
        ("log10", f64::log10, |r| vec![r.number(-1000, 1000)]),
        ("log1p", f64::ln_1p, |r| vec![r.number(-20, 60)]),
        ("cbrt", f64::cbrt, |r| vec![r.number(-60, 60)]),
        ("tgamma", |x| unsafe { tgamma(x) }, |r| vec![r.number(-10, 7)]),
        ("lgamma", |x| unsafe { lgamma(x) }, |r| vec![r.number(-10, 60)]),
        ("erf", |x| unsafe { erf(x) }, |r| vec![r.number(-20, 2)]),
    ];
    for (n, (name, of, draw)) in one.iter().enumerate() {
        let mut r = Random(100 + n as u64);
        for _ in 0..COUNT {
            let x = draw(&mut r)[0];
            println!("{name}\t{:016x}\t\t{:016x}", x.to_bits(), of(black_box(x)).to_bits());
        }
    }
    let two: [(&str, Two, Draw); 3] = [
        ("pow", f64::powf, |r| vec![r.number(-10, 10), r.signed(-6, 6)]),
        ("atan2", f64::atan2, |r| vec![r.signed(-20, 20), r.signed(-20, 20)]),
        ("hypot", f64::hypot, |r| vec![r.number(-20, 20), r.number(-20, 20)]),
    ];
    for (n, (name, of, draw)) in two.iter().enumerate() {
        let mut r = Random(200 + n as u64);
        for _ in 0..COUNT {
            let given = draw(&mut r);
            let answer = of(black_box(given[0]), black_box(given[1]));
            println!("{name}\t{:016x}\t{:016x}\t{:016x}", given[0].to_bits(), given[1].to_bits(), answer.to_bits());
        }
    }
    let mut r = Random(300);
    for _ in 0..COUNT {
        let x = r.number(-20, 4);
        println!("erfc\t{:016x}\t\t{:016x}", x.to_bits(), unsafe { erfc(black_box(x)) }.to_bits());
    }
}

/// The system library's answers to a file of questions: the function, the kind of question and the arguments' bits.
fn library(file: &str) {
    use std::io::Write;
    let text = std::fs::read_to_string(file).expect("the file of questions");
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let number = |at: usize| f64::from_bits(u64::from_str_radix(fields[at], 16).expect("the bits of a number"));
        let x = black_box(number(2));
        let answer = match fields[0] {
            "sin" => x.sin(),
            "cos" => x.cos(),
            "tan" => x.tan(),
            "asin" => x.asin(),
            "acos" => x.acos(),
            "atan" => x.atan(),
            "sinh" => x.sinh(),
            "cosh" => x.cosh(),
            "tanh" => x.tanh(),
            "exp" => x.exp(),
            "exp2" => x.exp2(),
            "expm1" => x.exp_m1(),
            "log" => x.ln(),
            "log2" => x.log2(),
            "log10" => x.log10(),
            "log1p" => x.ln_1p(),
            "cbrt" => x.cbrt(),
            "pow" => x.powf(black_box(number(3))),
            "atan2" => x.atan2(black_box(number(3))),
            other => panic!("{other}: not a function asked here"),
        };
        writeln!(out, "{line}\t{:016x}", answer.to_bits()).expect("written");
    }
}

unsafe extern "C" {
    #[link_name = "asinh"]
    fn c_asinh(x: f64) -> f64;
    #[link_name = "acosh"]
    fn c_acosh(x: f64) -> f64;
    #[link_name = "atanh"]
    fn c_atanh(x: f64) -> f64;
}

/// Ways to calculate the three functions of Excel for Mac that are not the library's own.
fn excel_for_mac(file: &str) {
    use std::f64::consts::FRAC_PI_2;
    type One = fn(f64) -> f64;
    fn root(x: f64) -> f64 {
        (1.0 - x * x).sqrt()
    }
    fn root_of_parts(x: f64) -> f64 {
        ((1.0 - x) * (1.0 + x)).sqrt()
    }
    // Excel for Windows' own formulas (`ported::asin`, `ported::acoth`), but with each step rounded once.
    fn excels_asin(x: f64) -> f64 {
        let first = 1.0 - x;
        (x / (first * (2.0 - first)).sqrt()).atan()
    }
    fn excels_acoth(x: f64) -> f64 {
        let a = x.abs();
        let size = if a < 3.69662725 {
            0.5 * ((a + 1.0) / (a - 1.0)).ln()
        } else {
            let (mut sum, mut power) = (1.0 / a, a);
            for k in 1..32 {
                power *= a * a;
                let next = sum + 1.0 / (f64::from(2 * k + 1) * power);
                if next == sum {
                    break;
                }
                sum = next;
            }
            sum
        };
        size.copysign(x)
    }
    let asin: [(&str, One); 8] = [
        ("Excel's own formula", excels_asin),
        ("asin(x)", f64::asin),
        ("atan(x/sqrt(1-x*x))", |x| (x / root(x)).atan()),
        ("atan(x/sqrt((1-x)*(1+x)))", |x| (x / root_of_parts(x)).atan()),
        ("atan2(x, sqrt(1-x*x))", |x| x.atan2(root(x))),
        ("atan2(x, sqrt((1-x)*(1+x)))", |x| x.atan2(root_of_parts(x))),
        ("2*atan(x/(1+sqrt(1-x*x)))", |x| 2.0 * (x / (1.0 + root(x))).atan()),
        ("pi/2-acos(x)", |x| FRAC_PI_2 - x.acos()),
    ];
    let more: [(&str, One); 7] = [
        ("acos(x)", f64::acos),
        ("atan2(sqrt(1-x*x), x)", |x| root(x).atan2(x)),
        ("atan2(sqrt((1-x)*(1+x)), x)", |x| root_of_parts(x).atan2(x)),
        ("2*atan(sqrt((1-x)/(1+x)))", |x| 2.0 * ((1.0 - x) / (1.0 + x)).sqrt().atan()),
        ("2*atan2(sqrt(1-x), sqrt(1+x))", |x| 2.0 * (1.0 - x).sqrt().atan2((1.0 + x).sqrt())),
        ("pi/2-atan(x/sqrt(1-x*x)) in one", |x| -(x / root(x)).atan() + FRAC_PI_2),
        ("2*asin(sqrt((1-x)/2))", |x| 2.0 * ((1.0 - x) / 2.0).sqrt().asin()),
    ];
    let acoth: [(&str, One); 11] = [
        ("Excel's own formula", excels_acoth),
        ("atanh(1/x)", |x| unsafe { c_atanh(1.0 / x) }),
        ("log((x+1)/(x-1))/2", |x| ((x + 1.0) / (x - 1.0)).ln() / 2.0),
        ("(log(x+1)-log(x-1))/2", |x| ((x + 1.0).ln() - (x - 1.0).ln()) / 2.0),
        ("log((1+1/x)/(1-1/x))/2", |x| ((1.0 + 1.0 / x) / (1.0 - 1.0 / x)).ln() / 2.0),
        ("(log(1+1/x)-log(1-1/x))/2", |x| ((1.0 + 1.0 / x).ln() - (1.0 - 1.0 / x).ln()) / 2.0),
        ("(log1p(1/x)-log1p(-1/x))/2", |x| ((1.0 / x).ln_1p() - (-1.0 / x).ln_1p()) / 2.0),
        ("log1p(2/(x-1))/2", |x| (2.0 / (x - 1.0)).ln_1p() / 2.0),
        ("log1p(2*y/(1-y))/2, y=1/x", |x| {
            let y = 1.0 / x;
            (2.0 * y / (1.0 - y)).ln_1p() / 2.0
        }),
        ("log(sqrt((x+1)/(x-1)))", |x| ((x + 1.0) / (x - 1.0)).sqrt().ln()),
        ("log(1+2/(x-1))/2", |x| (1.0 + 2.0 / (x - 1.0)).ln() / 2.0),
    ];
    let text = std::fs::read_to_string(file).expect("the file of Excel for Mac's answers");
    let column = if cfg!(target_arch = "aarch64") { 6 } else { 7 };
    let bits = |text: &str| u64::from_str_radix(text.trim_start_matches("0x"), 16).unwrap();
    for name in ["ASIN", "ACOS", "ACOTH", "SIN", "COS", "TAN", "ATAN", "LN", "EXP"] {
        let rows: Vec<(f64, u64)> = text.lines().skip(1).map(|line| line.split('\t').collect::<Vec<_>>())
            .filter(|row| row[3] == name && row[5].starts_with("B1=0x") && row[column].starts_with("0x") && !row[5].contains(' '))
            .map(|row| (f64::from_bits(bits(&row[5][3..])), bits(row[column])))
            .collect();
        let mut ways: Vec<(String, Box<dyn Fn(f64) -> f64>)> = Vec::new();
        match name {
            "ASIN" => ways.extend(asin.map(|(way, of)| (way.to_owned(), Box::new(of) as _))),
            "ACOS" => {
                ways.extend(more.map(|(way, of)| (way.to_owned(), Box::new(of) as _)));
                ways.extend(asin.map(|(way, of)| (format!("pi/2-{way}"), Box::new(move |x| FRAC_PI_2 - of(x)) as _)));
            }
            "ACOTH" => ways.extend(acoth.map(|(way, of)| (way.to_owned(), Box::new(of) as _))),
            _ => {
                let of: One = match name {
                    "SIN" => f64::sin,
                    "COS" => f64::cos,
                    "TAN" => f64::tan,
                    "ATAN" => f64::atan,
                    "LN" => f64::ln,
                    _ => f64::exp,
                };
                ways.push((name.to_lowercase(), Box::new(of)));
            }
        }
        for (way, of) in ways {
            let same = rows.iter().filter(|(x, want)| of(black_box(*x)).to_bits() == *want).count();
            println!("{name}\t{way}\t{same} of {}", rows.len());
        }
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |at: usize, usual: u64| args.get(at).map_or(usual, |text| text.parse().expect("a number"));
    let all = |show: Option<&str>, many, seed| {
        // The blocks come out in any order: their names say which is which.
        let (next, wrong) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    loop {
                        match next.fetch_add(1, Ordering::Relaxed) {
                            0 => drop(wrong.fetch_add(exact(show) as usize, Ordering::Relaxed)),
                            1 => texts(show, 400_000),
                            at @ 2..=24 => calendar(show, at - 1),
                            at if at - 25 < FUNCTIONS.len() => function(show, at - 25, many, seed),
                            _ => break,
                        }
                    }
                });
            }
        });
        wrong.into_inner()
    };
    match args.first().map(String::as_str) {
        Some("same") => {
            let wrong = all(None, number(1, 100_000), number(2, 1));
            eprintln!("{} {}, {wrong} wrong", std::env::consts::OS, std::env::consts::ARCH);
            return if wrong == 0 { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE };
        }
        Some("block") => {
            all(Some(&args[1]), number(2, 100_000), number(3, 1));
        }
        Some("system") => system(),
        Some("library") => library(&args[1]),
        Some("excel-for-mac") => excel_for_mac(&args[1]),
        _ => {
            eprintln!("machine-probe same [ANSWERS A FUNCTION] [SEED] | block NAME [ANSWERS A FUNCTION] [SEED] | system | library FILE | excel-for-mac FILE");
            return std::process::ExitCode::FAILURE;
        }
    }
    std::process::ExitCode::SUCCESS
}

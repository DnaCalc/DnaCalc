use super::counter::{position, unit};
use super::numeric::{compact_to_f64, f64_to_compact, is_value2_exact, pow_u64, pow2_f64};
use super::{Argument, Result};
use std::cell::Cell;
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub(super) enum Expr {
    Number(f64),
    Axis(usize),
    Neg(Box<Expr>),
    Binary(char, Box<Expr>, Box<Expr>),
    Apply(Function, Vec<Expr>),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Function {
    Floor,
    Trunc,
    Abs,
    Sqrt,
    NextUp,
    NextDown,
    Min,
    Max,
    Clamp,
    Pow2,
    Pow10,
    Powi,
}
impl Function {
    pub(super) fn named(name: &str) -> Option<(Self, usize)> {
        use Function::*;
        Some(match name {
            "floor" => (Floor, 1),
            "trunc" => (Trunc, 1),
            "abs" => (Abs, 1),
            "sqrt" => (Sqrt, 1),
            "nextup" => (NextUp, 1),
            "nextdown" => (NextDown, 1),
            "min" => (Min, 2),
            "max" => (Max, 2),
            "clamp" => (Clamp, 3),
            "pow2" => (Pow2, 1),
            "pow10" => (Pow10, 1),
            "powi" => (Powi, 2),
            _ => return None,
        })
    }
}

pub(super) struct Env<'a> {
    pub axes: &'a [Axis],
    values: Vec<Option<Argument>>,
    derived: Vec<Cell<Option<f64>>>,
}
impl<'a> Env<'a> {
    pub fn new(axes: &'a [Axis]) -> Self {
        Self {
            axes,
            values: vec![None; axes.len()],
            derived: (0..axes.len()).map(|_| Cell::new(None)).collect(),
        }
    }
    pub fn bind(&mut self, axis: usize, value: Option<Argument>) {
        self.values[axis] = value;
        for cached in &self.derived {
            cached.set(None);
        }
    }
    pub fn get(&self, axis: usize) -> Result<Argument> {
        if let Some(value) = &self.values[axis] {
            return Ok(value.clone());
        }
        if let Axis::Derived(expr) = &self.axes[axis] {
            if let Some(value) = self.derived[axis].get() {
                return Ok(Argument::number(value));
            }
            let value = expr.eval(self)?;
            self.derived[axis].set(Some(value));
            return Ok(Argument::number(value));
        }
        Err("axis is not bound by the space".into())
    }
}

pub(super) fn integer(value: f64) -> Result<i64> {
    if value.fract() != 0.0 || value.abs() > (1u64 << 53) as f64 {
        return Err(format!("{value} is not an exact integer"));
    }
    Ok(value as i64)
}

fn bit_step(value: f64, delta: i128) -> Result<f64> {
    if !is_value2_exact(value) {
        return Err("a bit step needs a Value2-exact centre".into());
    }
    f64_to_compact(value)
        .checked_add(delta)
        .and_then(compact_to_f64)
        .ok_or_else(|| "an ulp step leaves the finite doubles".into())
}

// Arithmetic NaN signs and payloads vary by target. They can change the length of
// distinct() even when every eventual call argument is finite.
fn arithmetic(value: f64) -> f64 {
    let bits = value.to_bits();
    let magnitude = bits & 0x7fff_ffff_ffff_ffff;
    f64::from_bits(if magnitude > 0x7ff0_0000_0000_0000 {
        0x7ff8_0000_0000_0000
    } else {
        bits
    })
}

impl Expr {
    fn dependencies(&self, out: &mut BTreeSet<usize>) {
        match self {
            Self::Axis(i) => {
                out.insert(*i);
            }
            Self::Number(_) => {}
            Self::Neg(a) => a.dependencies(out),
            Self::Binary(_, a, b) => {
                a.dependencies(out);
                b.dependencies(out);
            }
            Self::Apply(_, args) => {
                for a in args {
                    a.dependencies(out);
                }
            }
        }
    }

    pub fn eval(&self, env: &Env<'_>) -> Result<f64> {
        Ok(match self {
            Self::Number(n) => *n,
            Self::Axis(a) => env
                .get(*a)?
                .as_number()
                .ok_or("expected a number in expression")?,
            Self::Neg(x) => -x.eval(env)?,
            Self::Binary(op, l, r) => {
                let (a, b) = (l.eval(env)?, r.eval(env)?);
                arithmetic(match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    _ => unreachable!(),
                })
            }
            Self::Apply(f, args) => {
                use Function::*;
                let a = args[0].eval(env)?;
                let min = |a, b| if b < a { b } else { a };
                let max = |a, b| if b > a { b } else { a };
                match f {
                    Floor if a.is_finite() => a.floor(),
                    Trunc if a.is_finite() => a.trunc(),
                    Floor | Trunc => a,
                    Abs => a.abs(),
                    Sqrt => arithmetic(a.sqrt()),
                    NextUp => bit_step(a, 1)?,
                    NextDown => bit_step(a, -1)?,
                    Min => min(a, args[1].eval(env)?),
                    Max => max(a, args[1].eval(env)?),
                    Clamp => min(max(a, args[1].eval(env)?), args[2].eval(env)?),
                    Pow2 => {
                        let e = integer(a)?;
                        if !(-1022..=1023).contains(&e) {
                            return Err("pow2 exponent outside -1022..1023".into());
                        }
                        pow2_f64(e as i32)
                    }
                    Pow10 => {
                        let e = integer(a)?;
                        if !(0..=22).contains(&e) {
                            return Err("pow10 exponent outside 0..22".into());
                        }
                        10u128.pow(e as u32) as f64
                    }
                    Powi => {
                        let e = u64::try_from(integer(args[1].eval(env)?)?)
                            .map_err(|_| "negative powi exponent")?;
                        arithmetic(pow_u64(a, e))
                    }
                }
            }
        })
    }
}

#[derive(Debug)]
pub(super) enum Axis {
    List(Vec<Argument>),
    Ints(Expr, Expr, i64),
    Decimal {
        first: i64,
        step: i64,
        scale: f64,
        count: u64,
    },
    Dyadic(i64, i64, Expr),
    Binades(i64, i64),
    Decades(i128, i128, Vec<String>),
    Around(Expr, i128, i128),
    Distinct(Vec<Expr>),
    Cat(Vec<Axis>),
    Random(Draw),
    Derived(Expr),
}

#[derive(Debug)]
pub(super) enum Draw {
    Uniform(f64, f64),
    LogUniform(i64, i64),
    RandInt(i128, i128),
    Mantissa,
    Strat(f64, f64, Option<u64>, f64),
}

impl Draw {
    pub fn draw(&self, u: u64, mantissa: u64, i: u64) -> Argument {
        let v = match *self {
            Self::Uniform(lo, hi) => lo + (hi - lo) * unit(u),
            Self::LogUniform(lo, hi) => {
                let exponent = lo + position(u, (hi - lo) as u64) as i64 + 1023;
                f64::from_bits(((exponent as u64) << 52) | (mantissa & ((1 << 52) - 1)))
            }
            Self::RandInt(lo, hi) => {
                // Bias signed coordinates into u128 order. Split the width into two words so
                // floor(u * width / 2^64) is exact even when the interval spans all of i128.
                let sign = 1u128 << 127;
                let lower = (lo as u128) ^ sign;
                let distance = ((hi as u128) ^ sign) - lower;
                let offset = match distance.checked_add(1) {
                    Some(width) => {
                        u128::from(u) * (width >> 64) + u128::from(position(u, width as u64))
                    }
                    None => u128::from(u) << 64,
                };
                (((lower + offset) ^ sign) as i128) as f64
            }
            Self::Mantissa => f64::from_bits(0x3ff0_0000_0000_0000 | (u >> 12)),
            Self::Strat(lo, hi, period, denominator) => {
                let stratum = period.map_or(i, |k| i % k);
                lo + (hi - lo) * ((stratum as f64 + unit(u)) / denominator)
            }
        };
        Argument::number(arithmetic(v))
    }
}

pub(super) fn count(first: i64, last: i64, step: i64) -> Result<u64> {
    if last < first {
        return Ok(0);
    }
    u64::try_from((i128::from(last) - i128::from(first)) / i128::from(step) + 1)
        .map_err(|_| "space length exceeds u64".into())
}

fn inclusive_len(first: i128, last: i128) -> Result<u64> {
    if last < first {
        return Ok(0);
    }
    u64::try_from(last.abs_diff(first))
        .ok()
        .and_then(|d| d.checked_add(1))
        .ok_or_else(|| "space length exceeds u64".into())
}

fn dyadic_scale(lo: i64, hi: i64, exponent: f64) -> Result<i64> {
    let e = integer(exponent)?;
    if !(0..=52).contains(&e) || u128::from(lo.unsigned_abs().max(hi.unsigned_abs())) << e > 1 << 53
    {
        return Err("dyadic exponent or scaled bound out of range".into());
    }
    Ok(1 << e)
}

fn distinct(exprs: &[Expr], env: &Env<'_>) -> Result<Vec<u64>> {
    let mut values = Vec::with_capacity(exprs.len());
    for e in exprs {
        let v = e.eval(env)?.to_bits();
        if !values.contains(&v) {
            values.push(v);
        }
    }
    Ok(values)
}

impl Axis {
    /// With length_only, skip dependencies which change values but leave the axis length fixed.
    pub fn dependencies(&self, length_only: bool) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        match self {
            Self::Ints(a, b, _) => {
                a.dependencies(&mut out);
                b.dependencies(&mut out);
            }
            Self::Dyadic(_, _, e) | Self::Derived(e) => e.dependencies(&mut out),
            Self::Distinct(exprs) => {
                for e in exprs {
                    e.dependencies(&mut out);
                }
            }
            Self::Around(e, _, _) if !length_only => e.dependencies(&mut out),
            Self::Cat(parts) => {
                for part in parts {
                    out.extend(part.dependencies(length_only));
                }
            }
            _ => {}
        }
        out
    }

    pub fn len(&self, env: &Env<'_>) -> Result<u64> {
        match self {
            Self::List(v) => Ok(v.len() as u64),
            Self::Ints(lo, hi, step) => {
                count(integer(lo.eval(env)?)?, integer(hi.eval(env)?)?, *step)
            }
            Self::Decimal { count, .. } => Ok(*count),
            Self::Dyadic(lo, hi, m) => {
                let s = dyadic_scale(*lo, *hi, m.eval(env)?)?;
                count(lo * s, hi * s, 1)
            }
            Self::Binades(lo, hi) => count(*lo, *hi, 1),
            Self::Around(_, lo, hi) => inclusive_len(*lo, *hi),
            Self::Decades(lo, hi, ms) => inclusive_len(*lo, *hi)?
                .checked_mul(ms.len() as u64)
                .ok_or_else(|| "space length exceeds u64".into()),
            Self::Distinct(xs) => Ok(distinct(xs, env)?.len() as u64),
            Self::Cat(parts) => parts.iter().try_fold(0u64, |sum, p| {
                sum.checked_add(p.len(env)?)
                    .ok_or_else(|| "space length exceeds u64".into())
            }),
            _ => Err("a product needs an enumerable axis".into()),
        }
    }

    pub fn nth(&self, env: &Env<'_>, i: u64) -> Result<Argument> {
        let v = match self {
            Self::List(xs) => return Ok(xs[i as usize].clone()),
            Self::Ints(lo, _, step) => {
                (i128::from(integer(lo.eval(env)?)?) + i128::from(i) * i128::from(*step)) as f64
            }
            Self::Decimal {
                first, step, scale, ..
            } => (i128::from(*first) + i128::from(i) * i128::from(*step)) as f64 / scale,
            Self::Dyadic(lo, hi, m) => {
                let s = dyadic_scale(*lo, *hi, m.eval(env)?)?;
                (lo * s + i as i64) as f64 / s as f64
            }
            Self::Binades(lo, _) => pow2_f64((*lo + i as i64) as i32),
            Self::Decades(lo, _, ms) => {
                let len = ms.len() as u64;
                format!("{}e{}", ms[(i % len) as usize], *lo + i128::from(i / len))
                    .parse()
                    .map_err(|_| "invalid decimal power")?
            }
            Self::Around(c, lo, _) => bit_step(c.eval(env)?, *lo + i128::from(i))?,
            Self::Distinct(xs) => f64::from_bits(distinct(xs, env)?[i as usize]),
            Self::Cat(parts) => {
                let mut offset = i;
                for p in parts {
                    let n = p.len(env)?;
                    if offset < n {
                        return p.nth(env, offset);
                    }
                    offset -= n;
                }
                return Err("cat index out of bounds".into());
            }
            _ => return Err("axis cannot be indexed".into()),
        };
        Ok(Argument::number(v))
    }
}

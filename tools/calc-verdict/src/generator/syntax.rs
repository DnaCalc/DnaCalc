//! Tokens retain their spelling for canonical recipe identities.
use super::axis::{Axis, Draw, Expr, Function, count};
use super::numeric::pow2_f64;
use super::space::SpaceSpec;
use super::{Argument, Result};
use crate::value::ExcelText;

fn ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

pub(super) fn tokens(line: &str) -> Result<Vec<&str>> {
    let b = line.as_bytes();
    let mut at = 0;
    let mut out = Vec::new();
    while at < b.len() {
        let start = at;
        let ch = b[at];
        at += 1;
        match ch {
            c if c.is_ascii_whitespace() => continue,
            c if !c.is_ascii() => {
                let ch = line[start..]
                    .chars()
                    .next()
                    .expect("character at token start");
                if !ch.is_whitespace() {
                    return Err(format!("invalid recipe token at byte {start}"));
                }
                at = start + ch.len_utf8();
                continue;
            }
            b'"' => loop {
                let c = *b.get(at).ok_or("unterminated string")?;
                at += 1;
                if c == b'"' {
                    if b.get(at) == Some(&b'"') {
                        at += 1;
                    } else {
                        break;
                    }
                } else if c == b'\\' {
                    if at == b.len() {
                        return Err("unfinished string escape".into());
                    }
                    at += 1;
                }
            },
            b'0' if b.get(at) == Some(&b'x') => {
                at += 1;
                let digits = at;
                while b.get(at).is_some_and(u8::is_ascii_hexdigit) {
                    at += 1;
                }
                if at - digits != 16 || b.get(at).is_some_and(|c| ident(*c)) {
                    return Err("expected 16 hex digits for binary64 bits".into());
                }
            }
            b'0'..=b'9' => {
                while b.get(at).is_some_and(u8::is_ascii_digit) {
                    at += 1;
                }
                if b.get(at) == Some(&b'.') && b.get(at + 1).is_some_and(u8::is_ascii_digit) {
                    at += 1;
                    while b.get(at).is_some_and(u8::is_ascii_digit) {
                        at += 1;
                    }
                }
                if matches!(b.get(at), Some(b'e' | b'E')) {
                    at += 1;
                    if matches!(b.get(at), Some(b'+' | b'-')) {
                        at += 1;
                    }
                    if !b.get(at).is_some_and(u8::is_ascii_digit) {
                        return Err("missing decimal exponent".into());
                    }
                    while b.get(at).is_some_and(u8::is_ascii_digit) {
                        at += 1;
                    }
                }
            }
            b'#' => {
                while b.get(at).is_some_and(|c| {
                    c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, b'/' | b'_')
                }) {
                    at += 1;
                }
                if at == start + 1 {
                    return Err("empty error literal".into());
                }
                if matches!(b.get(at), Some(b'!' | b'?')) {
                    at += 1;
                }
            }
            b'.' if b.get(at) == Some(&b'.') => at += 1,
            c if c.is_ascii_alphabetic() || c == b'_' => {
                while at < b.len() {
                    if ident(b[at]) {
                        at += 1;
                    } else if b[at] == b'.' && b.get(at + 1).is_some_and(|x| ident(*x)) {
                        at += 1;
                    } else {
                        break;
                    }
                }
            }
            b'(' | b')' | b'=' | b',' | b'+' | b'-' | b'*' | b'/' | b'^' | b'&' => {}
            _ => return Err(format!("invalid recipe token at byte {start}")),
        }
        out.push(&line[start..at]);
    }
    Ok(out)
}

fn text_literal(s: &str) -> Result<ExcelText> {
    let mut units = Vec::new();
    let mut chars = s[1..s.len() - 1].chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => units.push(10),
                Some('r') => units.push(13),
                Some('t') => units.push(9),
                Some('\\') => units.push(92),
                Some('u') => {
                    let mut v = 0u16;
                    for _ in 0..4 {
                        v = (v << 4)
                            | chars
                                .next()
                                .and_then(|x| x.to_digit(16))
                                .ok_or("invalid UTF-16 escape")?
                                as u16;
                    }
                    units.push(v);
                }
                _ => return Err("invalid string escape".into()),
            },
            '"' => {
                if chars.next() != Some('"') {
                    return Err("expected a doubled quote".into());
                }
                units.push(34);
            }
            other => units.extend_from_slice(other.encode_utf16(&mut [0; 2])),
        }
    }
    Ok(ExcelText::from_utf16_code_units(units))
}

fn name(t: &str) -> bool {
    t.as_bytes()
        .first()
        .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
}
pub(super) fn axis_name(t: &str) -> bool {
    name(t)
        && !t.contains('.')
        && Function::named(t).is_none()
        && !matches!(
            t,
            "ints"
                | "list"
                | "dec"
                | "dyadic"
                | "ulps"
                | "around"
                | "uniform"
                | "loguniform"
                | "randint"
                | "mantissa"
                | "strat"
                | "distinct"
                | "cat"
                | "gen"
                | "batch"
                | "claim"
                | "call"
                | "space"
                | "sample"
                | "of"
                | "seed"
                | "step"
                | "in"
                | "TRUE"
                | "FALSE"
                | "blank"
        )
}

// Both integer and decimal grids have exact binary64 integer bounds. A step greater
// than i64::MAX crosses every possible grid after the first point.
fn positive_grid_step(text: &str) -> Result<i64> {
    let digits = text.trim_start_matches('0');
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("step must be positive".into());
    }
    Ok(digits.parse().unwrap_or(i64::MAX))
}

pub(super) struct Parser<'a> {
    t: &'a [&'a str],
    names: &'a [String],
}
impl<'a> Parser<'a> {
    pub fn new(t: &'a [&'a str], names: &'a [String]) -> Self {
        Self { t, names }
    }
    fn peek(&self) -> &'a str {
        self.t.first().copied().unwrap_or("")
    }
    fn take(&mut self) -> Result<&'a str> {
        let (next, rest) = self.t.split_first().ok_or("unexpected end of line")?;
        self.t = rest;
        Ok(*next)
    }
    pub(super) fn eat(&mut self, word: &str) -> bool {
        if self.peek() != word {
            return false;
        }
        self.t = &self.t[1..];
        true
    }
    pub fn expect(&mut self, word: &str) -> Result<()> {
        if !self.eat(word) {
            return Err(format!("expected {word}, found {:?}", self.peek()));
        }
        Ok(())
    }
    pub fn end(&self) -> Result<()> {
        if self.t.is_empty() {
            Ok(())
        } else {
            Err(format!("unexpected {:?}", self.peek()))
        }
    }
    pub fn name(&mut self) -> Result<&'a str> {
        let n = self.take()?;
        if !name(n) {
            return Err(format!("expected a name, found {n}"));
        }
        Ok(n)
    }
    fn axis_id(&mut self) -> Result<usize> {
        let n = self.name()?;
        self.names
            .iter()
            .position(|x| x == n)
            .ok_or_else(|| format!("{n} is not an earlier axis"))
    }
    fn sint(&mut self) -> Result<i64> {
        self.integer_text()?
            .parse()
            .map_err(|_| "integer out of range".into())
    }
    fn integer_text(&mut self) -> Result<String> {
        let negative = self.eat("-");
        let text = self.take()?;
        if !text.bytes().all(|c| c.is_ascii_digit()) {
            return Err("expected an integer literal".into());
        }
        let digits = text.trim_start_matches('0');
        Ok(if digits.is_empty() {
            "0".into()
        } else if negative {
            format!("-{digits}")
        } else {
            digits.into()
        })
    }
    fn decimal(&mut self) -> Result<String> {
        let neg = self.eat("-");
        let s = self.take()?;
        if !s.as_bytes()[0].is_ascii_digit() || s.bytes().any(|c| c != b'.' && !c.is_ascii_digit())
        {
            return Err(format!("expected a plain decimal, found {s}"));
        }
        Ok(if neg { format!("-{s}") } else { s.into() })
    }
    fn number(&mut self) -> Result<f64> {
        let neg = self.eat("-");
        let s = self.take()?;
        let value = if let Some(hex) = s.strip_prefix("0x") {
            f64::from_bits(u64::from_str_radix(hex, 16).map_err(|_| "invalid bits")?)
        } else if self.eat("^") {
            let exp = self.integer_text()?;
            match s {
                "2" => {
                    let e = exp
                        .parse::<i32>()
                        .ok()
                        .filter(|e| (-1022..=1023).contains(e))
                        .ok_or("invalid power literal")?;
                    pow2_f64(e)
                }
                "10" => format!("1e{exp}")
                    .parse()
                    .map_err(|_| "invalid decimal power")?,
                _ => return Err("invalid power literal".into()),
            }
        } else {
            if !s.as_bytes()[0].is_ascii_digit() {
                return Err(format!("expected a number, found {s}"));
            }
            s.parse().map_err(|_| "invalid number")?
        };
        Ok(if neg { -value } else { value })
    }
    fn literal(&mut self) -> Result<Argument> {
        let t = self.peek();
        Ok(match t {
            "blank" => {
                self.take()?;
                Argument::Blank
            }
            "FALSE" | "TRUE" => {
                self.take()?;
                Argument::Logical(t == "TRUE")
            }
            _ if t.starts_with('"') => {
                self.take()?;
                Argument::Text(text_literal(t)?)
            }
            _ if t.starts_with('#') => {
                self.take()?;
                Argument::Error(t.into())
            }
            _ => Argument::number(self.number()?),
        })
    }

    fn atom(&mut self) -> Result<Expr> {
        if self.eat("-") {
            return Ok(Expr::Neg(Box::new(self.atom()?)));
        }
        if self.eat("(") {
            let a = self.expr(0)?;
            self.expect(")")?;
            return Ok(a);
        }
        if name(self.peek()) {
            if self.t.get(1) == Some(&"(") {
                let n = self.name()?;
                let (f, arity) =
                    Function::named(n).ok_or_else(|| format!("unknown function {n}"))?;
                self.expect("(")?;
                let mut args = vec![self.expr(0)?];
                while self.eat(",") {
                    args.push(self.expr(0)?);
                }
                self.expect(")")?;
                if args.len() != arity {
                    return Err(format!("{n} takes {arity} arguments"));
                }
                return Ok(Expr::Apply(f, args));
            }
            return Ok(Expr::Axis(self.axis_id()?));
        }
        Ok(Expr::Number(self.number()?))
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        let mut left = self.atom()?;
        loop {
            let precedence = match self.peek() {
                "+" | "-" => 1,
                "*" | "/" => 2,
                _ => break,
            };
            if precedence < min {
                break;
            }
            let op = self.take()?.as_bytes()[0] as char;
            let right = self.expr(precedence + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    pub fn argument(&mut self) -> Result<super::CallArg> {
        if name(self.peek()) && !matches!(self.peek(), "TRUE" | "FALSE" | "blank") {
            Ok(super::CallArg::Axis(self.axis_id()?))
        } else {
            Ok(super::CallArg::Value(self.literal()?))
        }
    }
    fn range(&mut self) -> Result<(i64, i64)> {
        let lo = self.sint()?;
        self.expect("..")?;
        Ok((lo, self.sint()?))
    }
    fn wide_range(&mut self) -> Result<(i128, i128)> {
        let bound = |p: &mut Self| -> Result<i128> {
            p.integer_text()?
                .parse()
                .map_err(|_| "integer axis bound outside i128".into())
        };
        let lo = bound(self)?;
        self.expect("..")?;
        Ok((lo, bound(self)?))
    }
    fn end_list(&self) -> bool {
        matches!(self.peek(), "" | "," | ")")
    }

    pub fn axis(&mut self) -> Result<Axis> {
        let first = self.peek();
        if matches!(first, "pow2" | "pow10") && self.t.get(1) == Some(&"(") {
            return Ok(Axis::Derived(self.expr(0)?));
        }
        Ok(match first {
            "ints" => {
                self.take()?;
                let lo = self.expr(0)?;
                self.expect("..")?;
                let hi = self.expr(0)?;
                let step = if self.eat("step") {
                    positive_grid_step(&self.integer_text()?)?
                } else {
                    1
                };
                Axis::Ints(lo, hi, step)
            }
            "list" => {
                self.take()?;
                let mut xs = vec![self.literal()?];
                while !self.end_list() {
                    xs.push(self.literal()?);
                }
                Axis::List(xs)
            }
            "dec" => {
                self.take()?;
                self.dec_axis()?
            }
            "dyadic" => {
                self.take()?;
                let (lo, hi) = self.range()?;
                self.expect("/")?;
                self.expect("2")?;
                self.expect("^")?;
                let e = if name(self.peek()) {
                    Expr::Axis(self.axis_id()?)
                } else {
                    Expr::Number(self.sint()? as f64)
                };
                Axis::Dyadic(lo, hi, e)
            }
            "pow2" => {
                self.take()?;
                let (lo, hi) = self.range()?;
                if !(-1022..=1023).contains(&lo) || !(-1022..=1023).contains(&hi) {
                    return Err("pow2 exponent outside -1022..1023".into());
                }
                Axis::Binades(lo, hi)
            }
            "pow10" => {
                self.take()?;
                let (lo, hi) = self.wide_range()?;
                let mut ms = vec![];
                if self.eat("x") {
                    ms.push(self.decimal()?);
                    while !self.end_list() {
                        ms.push(self.decimal()?);
                    }
                } else {
                    ms.push("1".into());
                }
                Axis::Decades(lo, hi, ms)
            }
            "around" | "ulps" => {
                self.take()?;
                let centre = if self.peek() == "(" {
                    self.atom()?
                } else if name(self.peek()) {
                    Expr::Axis(self.axis_id()?)
                } else {
                    Expr::Number(self.number()?)
                };
                let (lo, hi) = self.wide_range()?;
                Axis::Around(centre, lo, hi)
            }
            "uniform" | "strat" => {
                self.take()?;
                let lo = self.number()?;
                self.expect("..")?;
                let hi = self.number()?;
                let kind = if first == "uniform" {
                    Draw::Uniform(lo, hi)
                } else {
                    self.expect("in")?;
                    let digits = self.integer_text()?;
                    let denominator: f64 = digits.parse().map_err(|_| "invalid stratum count")?;
                    if denominator < 1.0 || !denominator.is_finite() {
                        return Err("strat needs a finite positive stratum count".into());
                    }
                    // Every possible row index is in the first period when K exceeds u64.
                    Draw::Strat(lo, hi, digits.parse::<u64>().ok(), denominator)
                };
                Axis::Random(kind)
            }
            "loguniform" => {
                self.take()?;
                self.expect("2")?;
                self.expect("^")?;
                let lo = self.sint()?;
                self.expect("..")?;
                self.expect("2")?;
                self.expect("^")?;
                let hi = self.sint()?;
                if lo < -1022 || hi > 1024 || lo >= hi {
                    return Err("loguniform exponent out of range".into());
                }
                Axis::Random(Draw::LogUniform(lo, hi))
            }
            "mantissa" => {
                self.take()?;
                Axis::Random(Draw::Mantissa)
            }
            "randint" => {
                self.take()?;
                let (lo, hi) = self.wide_range()?;
                if hi < lo {
                    return Err("empty randint range".into());
                }
                Axis::Random(Draw::RandInt(lo, hi))
            }
            "distinct" => {
                self.take()?;
                self.expect("(")?;
                let mut xs = vec![self.expr(0)?];
                while self.eat(",") {
                    xs.push(self.expr(0)?);
                }
                self.expect(")")?;
                Axis::Distinct(xs)
            }
            "cat" => {
                self.take()?;
                self.expect("(")?;
                let mut parts = vec![self.axis()?];
                while self.eat(",") {
                    parts.push(self.axis()?);
                }
                self.expect(")")?;
                if parts
                    .iter()
                    .any(|p| matches!(p, Axis::Derived(_) | Axis::Random(_)))
                {
                    return Err("cat joins enumerable axes only".into());
                }
                Axis::Cat(parts)
            }
            _ => Axis::Derived(self.expr(0)?),
        })
    }

    fn dec_axis(&mut self) -> Result<Axis> {
        let a = self.decimal()?;
        self.expect("..")?;
        let b = self.decimal()?;
        self.expect("step")?;
        let s = self.decimal()?;
        let decimals = |v: &str| v.split_once('.').map_or(0, |(_, frac)| frac.len());
        let digits = decimals(&a).max(decimals(&b)).max(decimals(&s));
        if digits > 22 {
            return Err("dec permits at most 22 fractional digits".into());
        }
        let scaled = |v: &str| -> Result<i64> {
            let mut text = v.replace('.', "");
            text.push_str(&"0".repeat(digits - decimals(v)));
            text.parse()
                .map_err(|_| "scaled decimal out of range".into())
        };
        let first = scaled(&a)?;
        let last = scaled(&b)?;
        let mut step_digits = s.replace('.', "");
        step_digits.push_str(&"0".repeat(digits - decimals(&s)));
        let step = positive_grid_step(&step_digits)?;
        if first.unsigned_abs().max(last.unsigned_abs()) >= 1 << 53 {
            return Err("scaled decimal bounds must be below 2^53".into());
        }
        Ok(Axis::Decimal {
            first,
            step,
            scale: 10u128.pow(digits as u32) as f64,
            count: count(first, last, step)?,
        })
    }

    pub fn space(&mut self) -> Result<Vec<SpaceSpec>> {
        let mut terms = Vec::new();
        loop {
            terms.push(if self.eat("sample") {
                let count = self
                    .take()?
                    .parse::<u64>()
                    .map_err(|_| "expected unsigned u64 sample count")?;
                if count == 0 {
                    return Err("empty sample".into());
                }
                self.expect("of")?;
                self.expect("(")?;
                let mut axes = vec![self.axis_id()?];
                while self.eat(",") {
                    axes.push(self.axis_id()?);
                }
                self.expect(")")?;
                self.expect("seed")?;
                SpaceSpec::Sample {
                    count,
                    axes,
                    seed: self.integer_text()?,
                }
            } else {
                let mut groups = Vec::new();
                loop {
                    let mut group = vec![self.axis_id()?];
                    while self.eat("&") {
                        group.push(self.axis_id()?);
                    }
                    groups.push(group);
                    if !self.eat("*") {
                        break;
                    }
                }
                SpaceSpec::Product(groups)
            });
            if !self.eat("+") {
                break;
            }
        }
        self.end()?;
        Ok(terms)
    }
}

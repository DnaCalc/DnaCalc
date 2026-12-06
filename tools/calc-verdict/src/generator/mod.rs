//! Indexed, open-loop generator recipes. Expansion reads only the recipe and index.
//! Each call has its own identity and can be checked and sent to the witness path independently.
mod axis;
mod counter;
mod scan;
pub use scan::InputSummary;
pub mod numeric;
mod space;
mod syntax;

use crate::sha256_hex;
use crate::value::ExcelText;
use axis::{Axis, Draw, Env};
pub use counter::splitmix_output;
use space::{Space, SpaceSpec, closure};
use std::collections::BTreeSet;
use std::fmt::Write;
use syntax::{Parser, axis_name, tokens};

type Result<T> = std::result::Result<T, String>;

/// Typed cell arguments. Numbers retain their binary64 payload; text retains every UTF-16 unit.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum Argument {
    Number(u64),
    Logical(bool),
    Text(ExcelText),
    Error(String),
    Blank,
}
impl Argument {
    fn number(v: f64) -> Self {
        Self::Number(v.to_bits())
    }
    fn as_number(&self) -> Option<f64> {
        if let Self::Number(bits) = self {
            Some(f64::from_bits(*bits))
        } else {
            None
        }
    }
    /// Spelling used by the reference model's input-only golden vectors.
    pub fn token(&self) -> String {
        let mut out = String::new();
        self.write_token(&mut out);
        out
    }

    fn write_token(&self, out: &mut String) {
        match self {
            Self::Number(b) => write!(out, "{b:016x}").unwrap(),
            Self::Logical(b) => out.push_str(if *b { "TRUE" } else { "FALSE" }),
            Self::Blank => out.push_str("blank"),
            Self::Error(e) => out.push_str(e),
            Self::Text(s) => {
                out.push_str("t:");
                for unit in s.utf16_code_units() {
                    write!(out, "{unit:04x}").unwrap();
                }
            }
        }
    }
}

enum CallArg {
    Axis(usize),
    Value(Argument),
}

/// A recipe call, with its SHA-256 over the canonical batch and this call line.
pub struct Call {
    pub function: String,
    pub run_id: String,
    args: Vec<CallArg>,
}

/// One addressable space, possibly shared by more than one function call.
pub struct Batch {
    pub name: String,
    pub claim: String,
    pub canonical: String,
    pub batch_id: String,
    pub text_id: String,
    pub calls: Vec<Call>,
    axes: Vec<Axis>,
    spaces: Vec<Space>,
    ends: Vec<u64>,
}

impl Batch {
    pub fn len(&self) -> u64 {
        self.ends.last().copied().unwrap_or(0)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_exhaustive(&self) -> bool {
        exhaustive(&self.claim)
    }

    /// Reconstruct the selected call's typed cell arguments at a zero-based index.
    pub fn at(&self, i: u64, call: usize) -> Result<Vec<Argument>> {
        let mut env = Env::new(&self.axes);
        let mut args = Vec::new();
        let call = self.calls.get(call).ok_or("call index out of range")?;
        self.expand(i, call, &mut env, &mut args)?;
        Ok(args)
    }

    /// Visit a half-open index range in order. The borrowed row is reused between calls.
    pub fn visit(
        &self,
        range: std::ops::Range<u64>,
        call: usize,
        mut consume: impl FnMut(u64, &[Argument]) -> Result<()>,
    ) -> Result<()> {
        if range.start > range.end || range.end > self.len() {
            return Err(format!(
                "{}: range {:?} outside 0..{}",
                self.name,
                range,
                self.len()
            ));
        }
        let call = self.calls.get(call).ok_or("call index out of range")?;
        let mut env = Env::new(&self.axes);
        let mut args = Vec::with_capacity(call.args.len());
        for i in range {
            self.expand(i, call, &mut env, &mut args)?;
            consume(i, &args)?;
        }
        Ok(())
    }

    fn expand(
        &self,
        i: u64,
        call: &Call,
        env: &mut Env<'_>,
        out: &mut Vec<Argument>,
    ) -> Result<()> {
        let part = self.ends.partition_point(|end| *end <= i);
        let space = self
            .spaces
            .get(part)
            .ok_or_else(|| format!("{}: index {i} outside 0..{}", self.name, self.len()))?;
        let start = if part == 0 { 0 } else { self.ends[part - 1] };
        space
            .at(i - start, env)
            .map_err(|e| format!("{}: index {i}: {e}", self.name))?;
        out.clear();
        for (j, arg) in call.args.iter().enumerate() {
            let value = match arg {
                CallArg::Value(v) => v.clone(),
                CallArg::Axis(a) => env
                    .get(*a)
                    .map_err(|e| format!("{}: index {i}: argument {}: {e}", self.name, j + 1))?,
            };
            if value
                .as_number()
                .is_some_and(|n| !numeric::is_value2_exact(n))
            {
                return Err(format!(
                    "{}: index {i}: argument {} of {}: Value2 cannot carry {}",
                    self.name,
                    j + 1,
                    call.function,
                    value.token()
                ));
            }
            out.push(value);
        }
        Ok(())
    }
}

fn exhaustive(claim: &str) -> bool {
    claim
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|w| w.eq_ignore_ascii_case("exhaustive"))
}

struct Draft<'a> {
    name: &'a str,
    claim: Option<String>,
    axes: Vec<Axis>,
    names: Vec<String>,
    canonical: String,
    calls: Vec<(usize, Vec<&'a str>)>,
    space: Option<(String, Vec<SpaceSpec>)>,
}

impl<'a> Draft<'a> {
    fn new(name: &'a str) -> Result<Self> {
        if !name
            .as_bytes()
            .first()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            || !name
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._/-".contains(&c))
        {
            return Err(format!("invalid batch name {name:?}"));
        }
        Ok(Self {
            name,
            claim: None,
            axes: vec![],
            names: vec![],
            canonical: format!("gen 1\nbatch {name}\n"),
            calls: vec![],
            space: None,
        })
    }
    fn line(&mut self, line: &'a str, head: &str, rest: &str, line_no: usize) -> Result<()> {
        if head == "claim" {
            if rest.is_empty() || self.claim.is_some() {
                return Err("expected one non-empty claim".into());
            }
            self.claim = Some(rest.split_whitespace().collect::<Vec<_>>().join(" "));
            return Ok(());
        }
        let ts = tokens(line)?;
        let canonical = ts.join(" ") + "\n";
        let mut p = Parser::new(&ts, &self.names);
        match head {
            "call" => self.calls.push((line_no, ts)),
            "space" => {
                if self.space.is_some() {
                    return Err("expected one space per batch".into());
                }
                p.expect("space")?;
                self.space = Some((canonical, p.space()?));
            }
            _ => {
                if self.space.is_some() {
                    return Err("axes come before the space".into());
                }
                let name = p.name()?;
                if !axis_name(name) || self.names.iter().any(|n| n == name) {
                    return Err(format!("invalid or repeated axis name {name}"));
                }
                p.expect("=")?;
                let axis = p.axis()?;
                p.end()?;
                self.axes.push(axis);
                self.names.push(name.into());
                self.canonical.push_str(&canonical);
            }
        }
        Ok(())
    }
    fn validate(&self, spec: &SpaceSpec, claim: &str) -> Result<BTreeSet<usize>> {
        let sample = matches!(spec, SpaceSpec::Sample { .. });
        if sample && exhaustive(claim) {
            return Err("an exhaustive claim cannot include a sample".into());
        }
        let mut bound = BTreeSet::new();
        let mut strats = 0;
        for group in spec.groups() {
            for &a in group {
                match self.axes[a] {
                    Axis::Derived(_) => return Err("space cannot bind a derived axis".into()),
                    Axis::Random(_) if !sample => {
                        return Err("random axis has no length in a product".into());
                    }
                    Axis::Random(Draw::Strat(..)) => strats += 1,
                    _ => {}
                }
                for d in closure(&self.axes, self.axes[a].dependencies(false)) {
                    if !matches!(self.axes[d], Axis::Derived(_)) && !bound.contains(&d) {
                        return Err(format!(
                            "{} must be an earlier factor for {}",
                            self.names[d], self.names[a]
                        ));
                    }
                }
            }
            for &a in group {
                if !bound.insert(a) {
                    return Err("axis appears twice in a space term".into());
                }
            }
        }
        if strats > 1 {
            return Err("at most one strat axis per sample".into());
        }
        Ok(bound)
    }
    fn finish(mut self) -> Result<Batch> {
        let claim = self.claim.take().ok_or("no claim line")?;
        let (space_line, specs) = self.space.take().ok_or("no space line")?;
        self.canonical.push_str(&space_line);
        if self.calls.is_empty() {
            return Err("no call line".into());
        }
        let bindings = specs
            .iter()
            .map(|spec| self.validate(spec, &claim))
            .collect::<Result<Vec<_>>>()?;
        let mut calls = Vec::new();
        let mut functions = BTreeSet::new();
        let mut used = BTreeSet::new();
        let mut text = self.canonical.clone() + &format!("claim {claim}\n");
        for (line_no, ts) in self.calls {
            let mut p = Parser::new(&ts, &self.names);
            p.expect("call")?;
            let function = p.name()?.to_owned();
            p.expect("(")?;
            if !functions.insert(function.clone()) {
                return Err(format!("{function} is called twice"));
            }
            let mut args = vec![p.argument().map_err(|e| format!("line {line_no}: {e}"))?];
            while p.eat(",") {
                args.push(p.argument()?);
            }
            p.expect(")")?;
            p.end()?;
            let dependencies = closure(
                &self.axes,
                args.iter().filter_map(|a| match a {
                    CallArg::Axis(i) => Some(*i),
                    _ => None,
                }),
            );
            for bound in &bindings {
                if let Some(&a) = bound.difference(&dependencies).next() {
                    return Err(format!("{function} does not use axis {}", self.names[a]));
                }
                for &a in dependencies.difference(bound) {
                    if !matches!(self.axes[a], Axis::Derived(_)) {
                        return Err(format!("space does not bind axis {}", self.names[a]));
                    }
                }
            }
            used.extend(dependencies);
            let line = ts.join(" ") + "\n";
            text.push_str(&line);
            let run_id = sha256_hex((self.canonical.clone() + &line).as_bytes());
            calls.push(Call {
                function,
                args,
                run_id,
            });
        }
        if let Some(unused) = (0..self.axes.len()).find(|n| !used.contains(n)) {
            return Err(format!("axis {} is never used", self.names[unused]));
        }
        let mut entries = 0;
        let mut ends = Vec::new();
        let mut length = 0u64;
        let mut spaces = Vec::new();
        for spec in specs {
            let space = Space::build(self.name, spec, &self.axes, &self.names, &mut entries)?;
            length = length
                .checked_add(space.len())
                .ok_or("space length exceeds u64")?;
            ends.push(length);
            spaces.push(space);
        }
        Ok(Batch {
            name: self.name.into(),
            claim,
            batch_id: sha256_hex(self.canonical.as_bytes()),
            text_id: sha256_hex(text.as_bytes()),
            canonical: self.canonical,
            calls,
            axes: self.axes,
            spaces,
            ends,
        })
    }
}

/// Parse every batch in one dnacalc-gen/1 source. No Excel or filesystem access is required.
pub fn parse(source: &str) -> Result<Vec<Batch>> {
    let mut batches = Vec::new();
    let mut current: Option<Draft<'_>> = None;
    let mut version = false;
    let mut names = BTreeSet::new();
    for (line_no, line) in source.lines().enumerate() {
        let n = line_no + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (head, rest) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(h, r)| (h, r.trim()));
        if head == "gen" {
            if version || rest != "1" {
                return Err(format!("line {n}: expected one gen 1 header"));
            }
            version = true;
            continue;
        }
        if !version {
            return Err(format!("line {n}: expected gen 1"));
        }
        if head == "batch" {
            if let Some(d) = current.take() {
                let name = d.name;
                batches.push(d.finish().map_err(|e| format!("{name}: {e}"))?);
            }
            if !names.insert(rest) {
                return Err(format!("line {n}: repeated batch {rest}"));
            }
            current = Some(Draft::new(rest).map_err(|e| format!("line {n}: {e}"))?);
        } else {
            current
                .as_mut()
                .ok_or("expected a batch")?
                .line(line, head, rest, n)
                .map_err(|e| format!("line {n}: {e}"))?;
        }
    }
    let d = current.ok_or("no batch")?;
    let name = d.name;
    batches.push(d.finish().map_err(|e| format!("{name}: {e}"))?);
    Ok(batches)
}

//! The per-function test portfolio's classifier, version 1 (`dnacalc-portfolio-classifier/1`):
//! the kind of each argument, the numeric stratum of each number, the class of each result, the
//! regime cell an axes file declares, and the range of a set of rows held of declared.
//!
//! The specification is `docs/reference/function-test-kit.md`; the reference implementation is
//! `tests/fixtures/portfolio/classify.py`, whose `golden.json` this port reproduces. The design is
//! `docs/design/function-test-portfolio.md`, sections 3.1 and 4.
//!
//! Axes files (`dnacalc-axes/1`) are data: each axis is a list of named strata with conditions in
//! a small expression language, so no function has code here.

use crate::typed::error_name;
use crate::value::{CalcValue, CoreValue, WorksheetErrorCode};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The classifier's identifier; every number it produces is quoted with it.
pub const CLASSIFIER: &str = "dnacalc-portfolio-classifier/1";
/// The format string of an axes file.
pub const AXES_FORMAT: &str = "dnacalc-axes/1";

/// The twelve kinds of an argument.
pub const KINDS: [&str; 12] = [
    "number",
    "logical",
    "text-empty",
    "text-numeric",
    "text-other",
    "blank",
    "missing",
    "error",
    "array-1x1",
    "array-row",
    "array-column",
    "array-2d",
];

/// The 18 numeric strata: the two zeros, then eight bands on each sign.
pub const STRATA: [&str; 18] = [
    "+0",
    "-0",
    "neg/subnormal",
    "neg/below-1",
    "neg/one",
    "neg/int-below-2^31",
    "neg/non-integer",
    "neg/int-2^31-2^53",
    "neg/2^53-2^1000",
    "neg/from-2^1000",
    "pos/subnormal",
    "pos/below-1",
    "pos/one",
    "pos/int-below-2^31",
    "pos/non-integer",
    "pos/int-2^31-2^53",
    "pos/2^53-2^1000",
    "pos/from-2^1000",
];

/// Where an argument stood when Excel was asked: in a cell (or range), or written in the formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Cell,
    Literal,
}

fn numeric_text(units: &[u16]) -> bool {
    // ` *[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)? *`, matched against the whole text.
    let digit = |u: u16| (u16::from(b'0')..=u16::from(b'9')).contains(&u);
    let is = |u: u16, c: u8| u == u16::from(c);
    let mut i = 0;
    let n = units.len();
    while i < n && is(units[i], b' ') {
        i += 1;
    }
    if i < n && (is(units[i], b'+') || is(units[i], b'-')) {
        i += 1;
    }
    let int_start = i;
    while i < n && digit(units[i]) {
        i += 1;
    }
    let int_digits = i - int_start;
    if i < n && is(units[i], b'.') {
        i += 1;
        let frac_start = i;
        while i < n && digit(units[i]) {
            i += 1;
        }
        if int_digits == 0 && i == frac_start {
            return false;
        }
    } else if int_digits == 0 {
        return false;
    }
    if i < n && (is(units[i], b'e') || is(units[i], b'E')) {
        let mut j = i + 1;
        if j < n && (is(units[j], b'+') || is(units[j], b'-')) {
            j += 1;
        }
        let exp_start = j;
        while j < n && digit(units[j]) {
            j += 1;
        }
        if j > exp_start {
            i = j;
        }
    }
    while i < n && is(units[i], b' ') {
        i += 1;
    }
    i == n
}

/// The kind of an argument in the form it was asked in (`<kind>@literal` for a literal).
pub fn kind(value: &CalcValue, form: Form) -> String {
    let base = match value.core() {
        CoreValue::Number(_) => "number",
        CoreValue::Logical(_) => "logical",
        CoreValue::Text(text) => {
            let units = text.utf16_code_units();
            if units.is_empty() {
                "text-empty"
            } else if numeric_text(units) {
                "text-numeric"
            } else {
                "text-other"
            }
        }
        CoreValue::Empty => "blank",
        CoreValue::Missing => "missing",
        CoreValue::Error(_) => "error",
        CoreValue::Array(array) => {
            let shape = array.shape();
            if shape.rows * shape.cols == 1 {
                "array-1x1"
            } else if shape.rows == 1 {
                "array-row"
            } else if shape.cols == 1 {
                "array-column"
            } else {
                "array-2d"
            }
        }
        CoreValue::Reference(_) => "reference",
    };
    match form {
        // A formula has no literal for an empty cell, and an omitted argument has no form.
        Form::Literal if !matches!(base, "blank" | "missing") => format!("{base}@literal"),
        _ => base.to_owned(),
    }
}

/// The kinds a literal written in the formula can have: every kind but `blank` and `missing`.
pub fn literal_kinds() -> impl Iterator<Item = &'static str> {
    KINDS
        .iter()
        .copied()
        .filter(|k| !matches!(*k, "blank" | "missing"))
}

/// The stratum of a number: one of [`STRATA`], or `nan`, `neg/infinite` or `pos/infinite`, which
/// are none of them (Excel's arguments are finite; a reading can carry them).
pub fn stratum(x: f64) -> &'static str {
    if x.is_nan() {
        return "nan";
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0" } else { "+0" };
    }
    if x.is_infinite() {
        return if x < 0.0 {
            "neg/infinite"
        } else {
            "pos/infinite"
        };
    }
    let a = x.abs();
    let band = if a < f64::MIN_POSITIVE {
        0
    } else if a < 1.0 {
        1
    } else if a == 1.0 {
        2
    } else if a != a.floor() {
        4
    } else if a < 2f64.powi(31) {
        3
    } else if a < 2f64.powi(53) {
        5
    } else if a < 2f64.powi(1000) {
        6
    } else {
        7
    };
    STRATA[if x < 0.0 { 2 } else { 10 } + band]
}

/// The class of a result: its stratum for a number, `error:<wire name>`, or its kind.
pub fn result_class(value: &CalcValue) -> String {
    match value.core() {
        CoreValue::Number(x) => stratum(*x).to_owned(),
        CoreValue::Error(code) => format!("error:{}", error_name(*code)),
        _ => kind(value, Form::Cell),
    }
}

/// A value in the typed form (`typed.rs`), and `{"missing": true}` for an omitted argument: the
/// values of a version 2 witness set.
pub fn typed_value(node: &Value) -> Result<CalcValue, String> {
    if let Some(fields) = node.as_object()
        && fields.len() == 1
        && let Some(missing) = fields.get("missing")
    {
        return if missing.as_bool() == Some(true) {
            Ok(CalcValue::missing())
        } else {
            Err("missing must be true".to_owned())
        };
    }
    let bytes = serde_json::to_vec(node).map_err(|e| e.to_string())?;
    let parsed = crate::json::parse(&bytes, "value").map_err(|e| e.to_string())?;
    crate::typed::decode_value(&parsed, "value").map_err(|e| e.to_string())
}

// ---- the axes language ------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Name(String),
    Op(&'static str),
}

const OPS: [&str; 13] = [
    "<=", ">=", "==", "!=", "<", ">", "+", "-", "*", "/", "(", ")", ",",
];

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let space = |b: u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n');
    while i < bytes.len() {
        if space(bytes[i]) {
            i += 1;
            continue;
        }
        let b = bytes[i];
        if b.is_ascii_digit() || (b == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'.' {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                let mut j = i + 1;
                if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
                    j += 1;
                }
                let exp_start = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > exp_start {
                    i = j;
                }
            }
            let literal = &text[start..i];
            let value = literal
                .parse::<f64>()
                .map_err(|_| format!("{text:?}: cannot read the number {literal:?}"))?;
            out.push(Token::Num(value));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(Token::Name(text[start..i].to_owned()));
            continue;
        }
        let op = OPS
            .iter()
            .find(|op| text[i..].starts_with(**op))
            .ok_or_else(|| format!("cannot read {text:?} at {i}"))?;
        out.push(Token::Op(op));
        i += op.len();
    }
    Ok(out)
}

#[derive(Clone, Debug)]
enum Expr {
    Num(f64),
    True,
    Name(String),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Arith(&'static str, Box<Expr>, Box<Expr>),
    Compare(&'static str, Box<Expr>, Box<Expr>),
    Call(&'static str, Vec<Expr>),
}

const CALLS: [&str; 6] = ["floor", "abs", "sqrt", "min", "max", "pow2"];

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Token::Name(n)) if n == w)
    }

    fn op(&self) -> Option<&'static str> {
        match self.peek() {
            Some(Token::Op(op)) => Some(op),
            _ => None,
        }
    }

    fn fail<T>(&self) -> Result<T, String> {
        Err(format!("{:?}: unexpected token {}", self.text, self.at))
    }

    fn expect(&mut self, op: &str) -> Result<(), String> {
        if self.op() == Some(op) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!(
                "{:?}: expected {op} at token {}",
                self.text, self.at
            ))
        }
    }

    fn or(&mut self) -> Result<Expr, String> {
        let mut node = self.and()?;
        while self.word("or") {
            self.at += 1;
            node = Expr::Or(Box::new(node), Box::new(self.and()?));
        }
        Ok(node)
    }

    fn and(&mut self) -> Result<Expr, String> {
        let mut node = self.not()?;
        while self.word("and") {
            self.at += 1;
            node = Expr::And(Box::new(node), Box::new(self.not()?));
        }
        Ok(node)
    }

    fn not(&mut self) -> Result<Expr, String> {
        if self.word("not") {
            self.at += 1;
            return Ok(Expr::Not(Box::new(self.not()?)));
        }
        self.compare()
    }

    fn compare(&mut self) -> Result<Expr, String> {
        let node = self.sum()?;
        let is_compare = |op: Option<&'static str>| {
            op.filter(|op| ["<", "<=", ">", ">=", "==", "!="].contains(op))
        };
        if let Some(op) = is_compare(self.op()) {
            self.at += 1;
            let right = self.sum()?;
            if is_compare(self.op()).is_some() {
                return Err(format!("{:?}: one comparison at a time", self.text));
            }
            return Ok(Expr::Compare(op, Box::new(node), Box::new(right)));
        }
        Ok(node)
    }

    fn sum(&mut self) -> Result<Expr, String> {
        let mut node = self.product()?;
        while let Some(op @ ("+" | "-")) = self.op() {
            self.at += 1;
            node = Expr::Arith(op, Box::new(node), Box::new(self.product()?));
        }
        Ok(node)
    }

    fn product(&mut self) -> Result<Expr, String> {
        let mut node = self.unary()?;
        while let Some(op @ ("*" | "/")) = self.op() {
            self.at += 1;
            node = Expr::Arith(op, Box::new(node), Box::new(self.unary()?));
        }
        Ok(node)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.op() == Some("-") {
            self.at += 1;
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        self.atom()
    }

    fn atom(&mut self) -> Result<Expr, String> {
        match self.peek().cloned() {
            Some(Token::Num(x)) => {
                self.at += 1;
                Ok(Expr::Num(x))
            }
            Some(Token::Op("(")) => {
                self.at += 1;
                let node = self.or()?;
                self.expect(")")?;
                Ok(node)
            }
            Some(Token::Name(name)) if !["and", "or", "not"].contains(&name.as_str()) => {
                self.at += 1;
                if let Some(call) = CALLS.iter().find(|c| **c == name)
                    && self.op() == Some("(")
                {
                    self.at += 1;
                    let mut args = vec![self.or()?];
                    while self.op() == Some(",") {
                        self.at += 1;
                        args.push(self.or()?);
                    }
                    self.expect(")")?;
                    return Ok(Expr::Call(call, args));
                }
                Ok(if name == "true" {
                    Expr::True
                } else {
                    Expr::Name(name)
                })
            }
            _ => self.fail(),
        }
    }
}

fn parse(text: &str) -> Result<Expr, String> {
    let mut parser = Parser {
        text,
        tokens: tokens(text)?,
        at: 0,
    };
    let node = parser.or()?;
    if parser.at != parser.tokens.len() {
        return parser.fail();
    }
    Ok(node)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Val {
    Number(f64),
    Truth(bool),
}

fn number(v: Val) -> Result<f64, String> {
    match v {
        Val::Number(x) => Ok(x),
        Val::Truth(_) => Err("a truth value where a number is needed".to_owned()),
    }
}

fn truth(v: Val, what: &str) -> Result<bool, String> {
    match v {
        Val::Truth(b) => Ok(b),
        Val::Number(_) => Err(format!("{what} takes truth values")),
    }
}

fn evaluate(node: &Expr, env: &BTreeMap<String, f64>) -> Result<Val, String> {
    Ok(match node {
        Expr::Num(x) => Val::Number(*x),
        Expr::True => Val::Truth(true),
        Expr::Name(name) => Val::Number(
            *env.get(name)
                .ok_or_else(|| format!("unknown name {name:?}"))?,
        ),
        Expr::Neg(a) => Val::Number(-number(evaluate(a, env)?)?),
        Expr::Not(a) => Val::Truth(!truth(evaluate(a, env)?, "not")?),
        Expr::And(a, b) => {
            Val::Truth(truth(evaluate(a, env)?, "and")? && truth(evaluate(b, env)?, "and")?)
        }
        Expr::Or(a, b) => {
            Val::Truth(truth(evaluate(a, env)?, "or")? || truth(evaluate(b, env)?, "or")?)
        }
        Expr::Arith(op, a, b) => {
            let (a, b) = (number(evaluate(a, env)?)?, number(evaluate(b, env)?)?);
            Val::Number(match *op {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                _ if b == 0.0 => return Err("division by zero".to_owned()),
                _ => a / b,
            })
        }
        Expr::Compare(op, a, b) => {
            let (a, b) = (number(evaluate(a, env)?)?, number(evaluate(b, env)?)?);
            Val::Truth(match *op {
                "<" => a < b,
                "<=" => a <= b,
                ">" => a > b,
                ">=" => a >= b,
                "==" => a == b,
                _ => a != b,
            })
        }
        Expr::Call(name, args) => {
            let args = args
                .iter()
                .map(|a| evaluate(a, env).and_then(number))
                .collect::<Result<Vec<_>, _>>()?;
            let one = || {
                if args.len() == 1 {
                    Ok(args[0])
                } else {
                    Err(format!("{name} takes one argument"))
                }
            };
            Val::Number(match *name {
                "floor" => one()?.floor(),
                "abs" => one()?.abs(),
                "sqrt" => {
                    let x = one()?;
                    if x < 0.0 {
                        return Err("sqrt of a negative number".to_owned());
                    }
                    x.sqrt()
                }
                "pow2" => {
                    let e = one()?;
                    if e != e.floor() || !(-1074.0..=1023.0).contains(&e) {
                        return Err("pow2 takes an integer from -1074 to 1023".to_owned());
                    }
                    let e = e as i32;
                    if e >= -1022 {
                        f64::from_bits(((e + 1023) as u64) << 52)
                    } else {
                        f64::from_bits(1u64 << (e + 1074))
                    }
                }
                _ => {
                    if args.len() < 2 {
                        return Err(format!("{name} takes two or more arguments"));
                    }
                    let mut best = args[0];
                    for &y in &args[1..] {
                        if (*name == "min" && y < best) || (*name == "max" && y > best) {
                            best = y;
                        }
                    }
                    best
                }
            })
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    Number,
    Flag,
}

/// A function's declared regimes (`dnacalc-axes/1`).
#[derive(Clone, Debug)]
pub struct Axes {
    function: String,
    aliases: Vec<String>,
    arity: usize,
    /// Rows may have any number of arguments: the first `arity - 1` and the last are classified.
    variadic: bool,
    inputs: Vec<Input>,
    forms: usize,
    lets: Vec<(String, Expr)>,
    axes: Vec<(String, Vec<(String, Expr)>)>,
    unreachable: Vec<BTreeMap<usize, String>>,
}

fn text_of<'a>(node: &'a Value, what: &str) -> Result<&'a str, String> {
    node.as_str()
        .ok_or_else(|| format!("{what}: a string is required"))
}

fn list_of<'a>(node: &'a Value, what: &str) -> Result<&'a Vec<Value>, String> {
    node.as_array()
        .ok_or_else(|| format!("{what}: a list is required"))
}

impl Axes {
    /// Reads an axes file.
    pub fn decode(bytes: &[u8]) -> Result<Axes, String> {
        let root: Value = serde_json::from_slice(bytes).map_err(|e| format!("axes: {e}"))?;
        if root["format"].as_str() != Some(AXES_FORMAT) {
            return Err(format!("axes: format is not {AXES_FORMAT}"));
        }
        let function = text_of(&root["function"], "axes.function")?.to_owned();
        let aliases = match root.get("aliases") {
            None => Vec::new(),
            Some(list) => list_of(list, "axes.aliases")?
                .iter()
                .map(|a| text_of(a, "axes.aliases[]").map(str::to_owned))
                .collect::<Result<_, _>>()?,
        };
        let arity = root["arity"]
            .as_u64()
            .ok_or("axes.arity: a whole number is required")? as usize;
        let inputs = list_of(&root["inputs"], "axes.inputs")?
            .iter()
            .map(|v| match v.as_str() {
                Some("number") => Ok(Input::Number),
                Some("flag") => Ok(Input::Flag),
                _ => Err(format!("axes.inputs: {v} is not number or flag")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if inputs.len() != arity {
            return Err("axes.inputs: one per argument is required".to_owned());
        }
        let forms = match root.get("forms") {
            None => 1,
            Some(f) => list_of(f, "axes.forms")?.len(),
        };
        let variadic = match root.get("variadic") {
            None => false,
            Some(v) => v.as_bool().ok_or("axes.variadic: true or false")?,
        };
        if variadic && arity < 2 {
            return Err("axes.variadic: a variadic file declares at least two positions".to_owned());
        }
        let mut lets = Vec::new();
        if let Some(list) = root.get("let") {
            for pair in list_of(list, "axes.let")? {
                let pair = list_of(pair, "axes.let[]")?;
                let [name, expr] = pair.as_slice() else {
                    return Err("axes.let[]: a name and an expression are required".to_owned());
                };
                lets.push((
                    text_of(name, "axes.let[].name")?.to_owned(),
                    parse(text_of(expr, "axes.let[].expression")?)?,
                ));
            }
        }
        let mut axes = Vec::new();
        for axis in list_of(&root["axes"], "axes.axes")? {
            let name = text_of(&axis["name"], "axes.axes[].name")?.to_owned();
            let mut strata = Vec::new();
            for pair in list_of(&axis["strata"], "axes.axes[].strata")? {
                let pair = list_of(pair, "axes.axes[].strata[]")?;
                let [label, cond] = pair.as_slice() else {
                    return Err(format!("axis {name}: a stratum is a label and a condition"));
                };
                strata.push((
                    text_of(label, "stratum label")?.to_owned(),
                    parse(text_of(cond, "stratum condition")?)?,
                ));
            }
            axes.push((name, strata));
        }
        let mut unreachable = Vec::new();
        if let Some(list) = root.get("unreachable") {
            for entry in list_of(list, "axes.unreachable")? {
                let wheres = entry["where"]
                    .as_object()
                    .ok_or("axes.unreachable[].where: an object is required")?;
                let mut pattern = BTreeMap::new();
                for (axis, label) in wheres {
                    let label = text_of(label, "axes.unreachable[].where")?;
                    let index = axes
                        .iter()
                        .position(|(name, strata)| {
                            name == axis && strata.iter().any(|(l, _)| l == label)
                        })
                        .ok_or_else(|| {
                            format!("unreachable entry names no stratum: {axis} = {label}")
                        })?;
                    pattern.insert(index, label.to_owned());
                }
                unreachable.push(pattern);
            }
        }
        Ok(Axes {
            function,
            aliases,
            arity,
            variadic,
            inputs,
            forms,
            lets,
            axes,
            unreachable,
        })
    }

    /// The function the file declares.
    /// The arity the file declares.
    pub fn arity(&self) -> usize {
        self.arity
    }

    /// The positions whose input is a flag (a number or a logical).
    pub fn flag_positions(&self) -> Vec<usize> {
        self.inputs
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, Input::Flag))
            .map(|(n, _)| n)
            .collect()
    }

    /// Whether the file declares the literal form beside the cell form.
    pub fn literal_forms(&self) -> bool {
        self.forms > 1
    }

    pub fn function(&self) -> &str {
        &self.function
    }

    /// Other names of the function that Excel answers identically and the file also serves.
    pub fn aliases(&self) -> &[String] {
        &self.aliases
    }

    /// Every combination of one stratum per axis, less those an `unreachable` entry matches.
    pub fn declared_cells(&self) -> BTreeSet<Vec<String>> {
        let mut cells: Vec<Vec<String>> = vec![Vec::new()];
        for (_, strata) in &self.axes {
            cells = cells
                .into_iter()
                .flat_map(|prefix| {
                    strata.iter().map(move |(label, _)| {
                        let mut cell = prefix.clone();
                        cell.push(label.clone());
                        cell
                    })
                })
                .collect();
        }
        cells
            .into_iter()
            .filter(|cell| {
                !self
                    .unreachable
                    .iter()
                    .any(|pattern| pattern.iter().all(|(i, label)| &cell[*i] == label))
            })
            .collect()
    }

    /// Whether rows may have any number of arguments (the file's `variadic`).
    pub fn variadic(&self) -> bool {
        self.variadic
    }

    /// The arguments of a row at the declared positions, with their forms where the file declares
    /// the literal form (`None` otherwise): every argument, or in a variadic file the first
    /// `arity - 1` and, from `arity` arguments on, the last.
    pub fn project(
        &self,
        args: &[CalcValue],
        forms: Option<&[Form]>,
    ) -> (Vec<CalcValue>, Option<Vec<Form>>) {
        let forms = forms.filter(|_| self.literal_forms());
        let keep: Vec<usize> = if self.variadic && args.len() > self.arity {
            (0..self.arity - 1).chain([args.len() - 1]).collect()
        } else {
            (0..args.len()).collect()
        };
        (
            keep.iter().map(|i| args[*i].clone()).collect(),
            forms.map(|f| keep.iter().map(|i| f[*i]).collect()),
        )
    }

    /// The regime cell of a row, `None` when an argument is not of the kind the function computes
    /// on, or an error of the file. In a variadic file the names are `count` (the number of
    /// arguments), `total` (their sum, left to right in binary64), `product` (their product, the
    /// same way), `least`, `greatest`, `largest` and `smallest` (the greatest and least
    /// magnitude), and `a1` on for the positions the row has.
    pub fn cell(&self, args: &[CalcValue]) -> Result<Option<Vec<String>>, String> {
        if !(args.len() == self.arity || (self.variadic && !args.is_empty())) {
            return Ok(None);
        }
        let mut numbers = Vec::with_capacity(args.len());
        for (i, value) in args.iter().enumerate() {
            let input = self.inputs[i.min(self.arity - 1)];
            numbers.push(match (input, value.core()) {
                (_, CoreValue::Number(x)) => *x,
                (Input::Flag, CoreValue::Logical(b)) => f64::from(u8::from(*b)),
                _ => return Ok(None),
            });
        }
        let mut env = BTreeMap::new();
        if self.variadic {
            let positions = if numbers.len() > self.arity {
                (0..self.arity - 1).chain([numbers.len() - 1]).collect::<Vec<_>>()
            } else {
                (0..numbers.len()).collect()
            };
            for (p, i) in positions.into_iter().enumerate() {
                env.insert(format!("a{}", p + 1), numbers[i]);
            }
            env.insert("count".to_owned(), numbers.len() as f64);
            env.insert("total".to_owned(), numbers.iter().fold(0.0, |t, x| t + x));
            let first = |better: fn(f64, f64) -> bool| {
                numbers[1..]
                    .iter()
                    .fold(numbers[0], |b, x| if better(*x, b) { *x } else { b })
            };
            env.insert("least".to_owned(), first(|x, b| x < b));
            env.insert("greatest".to_owned(), first(|x, b| x > b));
            env.insert(
                "largest".to_owned(),
                numbers.iter().fold(0.0, |b: f64, x| if x.abs() > b { x.abs() } else { b }),
            );
            env.insert(
                "smallest".to_owned(),
                numbers[1..].iter().fold(numbers[0].abs(), |b: f64, x| {
                    if x.abs() < b { x.abs() } else { b }
                }),
            );
            env.insert("product".to_owned(), numbers.iter().fold(1.0, |p, x| p * x));
        } else {
            for (i, x) in numbers.iter().enumerate() {
                env.insert(format!("a{}", i + 1), *x);
            }
        }
        for (name, expr) in &self.lets {
            let x = number(evaluate(expr, &env)?)?;
            env.insert(name.clone(), x);
        }
        let mut cell = Vec::new();
        for (axis, strata) in &self.axes {
            let mut found = None;
            for (label, cond) in strata {
                if truth(evaluate(cond, &env)?, "a stratum's condition")? {
                    found = Some(label.clone());
                    break;
                }
            }
            cell.push(found.ok_or_else(|| format!("axis {axis}: no stratum holds"))?);
        }
        Ok(Some(cell))
    }
}

/// The range of a set of rows: each part held, and declared where a declaration exists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Range {
    pub rows: usize,
    pub signatures: usize,
    pub typed: usize,
    pub typed_declared: usize,
    pub strata: usize,
    pub strata_declared: usize,
    /// Regime cells held of declared, and cells held outside the declaration, with an axes file.
    pub cells: Option<(usize, usize, usize)>,
    pub results: BTreeSet<String>,
}

/// One row as the classifier reads it.
#[derive(Clone, Copy, Debug)]
pub struct Row<'a> {
    pub args: &'a [CalcValue],
    /// One per argument; `None` means every argument stood in a cell.
    pub forms: Option<&'a [Form]>,
    pub result: &'a CalcValue,
}

/// The typed range items a row holds: `kind <i> <kind>` per argument, `error <i> <wire name>`
/// per error argument, and `pair <i> <kind> <j> <kind>` for every two positions `i < j`.
pub fn typed_items(args: &[CalcValue], forms: Option<&[Form]>) -> Vec<String> {
    let kinds: Vec<String> = args
        .iter()
        .enumerate()
        .map(|(i, v)| kind(v, forms.map_or(Form::Cell, |f| f[i])))
        .collect();
    let mut items = Vec::new();
    for (i, k) in kinds.iter().enumerate() {
        items.push(format!("kind {i} {k}"));
        for (j, other) in kinds.iter().enumerate().skip(i + 1) {
            items.push(format!("pair {i} {k} {j} {other}"));
        }
        if let CoreValue::Error(code) = args[i].core() {
            items.push(format!("error {i} {}", error_name(*code)));
        }
    }
    items
}

/// The numeric strata items a row holds: `stratum <i> <stratum>` for each argument that is a
/// number in one of the 18 strata.
pub fn strata_items(args: &[CalcValue]) -> Vec<String> {
    args.iter()
        .enumerate()
        .filter_map(|(i, v)| match v.core() {
            CoreValue::Number(x) if STRATA.contains(&stratum(*x)) => {
                Some(format!("stratum {i} {}", stratum(*x)))
            }
            _ => None,
        })
        .collect()
}

/// Every typed item declared at `arity`, with the literal form's kinds when `literal`.
pub fn declared_typed(arity: usize, literal: bool) -> Vec<String> {
    let kinds: Vec<String> = KINDS
        .iter()
        .map(|k| (*k).to_owned())
        .chain(
            literal_kinds()
                .filter(|_| literal)
                .map(|k| format!("{k}@literal")),
        )
        .collect();
    let mut items = Vec::new();
    for i in 0..arity {
        items.extend(kinds.iter().map(|k| format!("kind {i} {k}")));
        items.extend(
            WorksheetErrorCode::all()
                .into_iter()
                .map(|c| format!("error {i} {}", error_name(c))),
        );
        for j in i + 1..arity {
            for a in &kinds {
                items.extend(kinds.iter().map(|b| format!("pair {i} {a} {j} {b}")));
            }
        }
    }
    items
}

/// Every strata item declared at `arity`.
pub fn declared_strata(arity: usize) -> Vec<String> {
    (0..arity)
        .flat_map(|i| STRATA.iter().map(move |s| format!("stratum {i} {s}")))
        .collect()
}

/// The range of `rows` under classifier version 1, with `axes` when the function has a file.
pub fn measure<'a>(
    rows: impl IntoIterator<Item = Row<'a>>,
    axes: Option<&Axes>,
) -> Result<Range, String> {
    let mut range = Range::default();
    let (mut signatures, mut typed, mut strata, mut cells) = (
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeSet::new(),
    );
    let mut arity = 0;
    let literal = axes.is_some_and(Axes::literal_forms);
    for row in rows {
        range.rows += 1;
        arity = arity.max(row.args.len());
        let forms = row.forms.filter(|_| literal);
        let kinds: Vec<String> = row
            .args
            .iter()
            .enumerate()
            .map(|(i, v)| kind(v, forms.map_or(Form::Cell, |f| f[i])))
            .collect();
        signatures.insert(kinds);
        let (args, forms) = match axes {
            Some(axes) => axes.project(row.args, row.forms),
            None => (row.args.to_vec(), None),
        };
        typed.extend(typed_items(&args, forms.as_deref()));
        strata.extend(strata_items(&args));
        range.results.insert(result_class(row.result));
        if let Some(axes) = axes
            && let Some(cell) = axes.cell(row.args)?
        {
            cells.insert(cell);
        }
    }
    let arity = axes.map_or(arity, |a| a.arity);
    let kinds = KINDS.len() + if literal { literal_kinds().count() } else { 0 };
    let errors = WorksheetErrorCode::all().into_iter().count();
    range.signatures = signatures.len();
    range.typed = typed.len();
    range.typed_declared =
        arity * kinds + arity * errors + arity * arity.saturating_sub(1) / 2 * kinds * kinds;
    range.strata = strata.len();
    range.strata_declared = arity * STRATA.len();
    if let Some(axes) = axes {
        let declared = axes.declared_cells();
        let held = cells.iter().filter(|c| declared.contains(*c)).count();
        range.cells = Some((held, declared.len(), cells.len() - held));
    }
    Ok(range)
}

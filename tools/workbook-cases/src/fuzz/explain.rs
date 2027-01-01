//! What a formula's value must be, worked out here from its text and the values the other cells show. This
//! reader of formulas and its functions share no code with the engine, so a fault that every way of running a
//! case has in common still shows. It knows a part of the language and answers `None` for the rest, and wherever
//! Excel's own rule is subtle (dates in texts, wildcards, sorted lookups, ties in rounding).

use super::run::State;
use crate::scenario::{At, Standing, parse_cell, parse_range};

/// One value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Val {
    Empty,
    Number(f64),
    Text(String),
    Logical(bool),
    Error(u32),
}

use Val::{Empty, Error, Logical, Number, Text};

const DIV0: Val = Error(2007);
const VALUE: Val = Error(2015);
const REF: Val = Error(2023);
const NUM: Val = Error(2036);
const NA: Val = Error(2042);

/// A rectangle of cells on the sheet of this place in the workbook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub sheet: usize,
    pub first: At,
    pub last: At,
}

impl Area {
    pub fn rows(&self) -> usize {
        (self.last.0 - self.first.0 + 1) as usize
    }
    pub fn columns(&self) -> usize {
        (self.last.1 - self.first.1 + 1) as usize
    }
    pub fn meets(&self, other: &Area) -> bool {
        self.sheet == other.sheet
            && self.first.0.max(other.first.0) <= self.last.0.min(other.last.0)
            && self.first.1.max(other.first.1) <= self.last.1.min(other.last.1)
    }
    pub fn holds(&self, at: At) -> bool {
        (self.first.0..=self.last.0).contains(&at.0) && (self.first.1..=self.last.1).contains(&at.1)
    }
}

/// A table as the workbook holds it.
#[derive(Clone, Debug)]
pub(crate) struct TableFacts {
    pub name: String,
    pub area: Area,
    pub columns: Vec<String>,
    pub headers: u32,
    pub totals: u32,
}

/// What formulas can ask of a workbook beside its cells.
#[derive(Clone, Debug, Default)]
pub(crate) struct Facts {
    pub tables: Vec<TableFacts>,
    pub names: Vec<(String, String)>,
    /// Hidden rows by sheet, and whether a filter hides them.
    pub hidden: Vec<(usize, u32, bool)>,
    /// Array formulas entered over a range and data tables, whose cells do not follow from their own text.
    pub fixed: Vec<Area>,
    /// Those of them that are array formulas entered over a range.
    pub arrays: Vec<Area>,
    /// The cells each spilling formula filled when the workbook's file was saved, or its own cell.
    pub filled: Vec<Area>,
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Value(Val),
    Omitted,
    /// A cell or range, with the sheet's name where one is written. Rows or columns left out run to the edge.
    Reference(Option<String>, At, At),
    /// A defined name.
    Name(String),
    /// A table's name with what stands in its brackets.
    Table(String, String),
    Spill(Box<Node>),
    Call(String, Vec<Node>),
    Unary(char, Box<Node>),
    Binary(&'static str, Box<Node>, Box<Node>),
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

const ROWS: u32 = 1_048_576;
const COLUMNS: u32 = 16_384;

impl Reader<'_> {
    fn space(&mut self) {
        while self.text.get(self.at) == Some(&b' ') {
            self.at += 1;
        }
    }

    fn take(&mut self, wanted: &str) -> bool {
        self.space();
        let found = self.text[self.at..].starts_with(wanted.as_bytes());
        self.at += if found { wanted.len() } else { 0 };
        found
    }

    /// Operators from the loosest, level by level.
    fn level(&mut self, level: usize) -> Option<Node> {
        const LEVELS: [&[&str]; 5] = [
            &["<>", ">=", "<=", "=", ">", "<"],
            &["&"],
            &["+", "-"],
            &["*", "/"],
            &["^"],
        ];
        let Some(signs) = LEVELS.get(level) else {
            return self.signed();
        };
        let mut left = self.level(level + 1)?;
        while let Some(sign) = signs.iter().find(|sign| self.take(sign)) {
            let right = self.level(level + 1)?;
            left = Node::Binary(sign, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn signed(&mut self) -> Option<Node> {
        for sign in ['-', '+'] {
            if self.take(sign.encode_utf8(&mut [0; 4])) {
                return Some(Node::Unary(sign, Box::new(self.signed()?)));
            }
        }
        let mut node = self.primary()?;
        loop {
            if self.take("%") {
                node = Node::Unary('%', Box::new(node));
            } else if self.text.get(self.at) == Some(&b'#') {
                self.at += 1;
                node = Node::Spill(Box::new(node));
            } else {
                return Some(node);
            }
        }
    }

    fn primary(&mut self) -> Option<Node> {
        self.space();
        let start = self.at;
        match *self.text.get(self.at)? {
            b'(' => {
                self.at += 1;
                let inner = self.level(0)?;
                // A union has a comma here.
                self.take(")").then_some(inner)
            }
            b'"' => {
                let mut out = Vec::new();
                loop {
                    self.at += 1;
                    match *self.text.get(self.at)? {
                        b'"' if self.text.get(self.at + 1) == Some(&b'"') => {
                            self.at += 1;
                            out.push(b'"');
                        }
                        b'"' => break,
                        byte => out.push(byte),
                    }
                }
                self.at += 1;
                Some(Node::Value(Text(String::from_utf8(out).ok()?)))
            }
            b'\'' => {
                let end = start + 1 + self.text[start + 1..].iter().position(|b| *b == b'\'')?;
                let sheet = std::str::from_utf8(&self.text[start + 1..end])
                    .ok()?
                    .to_owned();
                self.at = end + 1;
                self.take("!").then_some(())?;
                self.reference(Some(sheet))
            }
            b'#' => {
                let errors = [
                    ("#REF!", 2023),
                    ("#N/A", 2042),
                    ("#DIV/0!", 2007),
                    ("#VALUE!", 2015),
                    ("#NUM!", 2036),
                ];
                let (_, code) = errors.into_iter().find(|(text, _)| self.take(text))?;
                // `#REF!A1` is what a reference to a deleted sheet reads.
                let ends = self
                    .text
                    .get(self.at)
                    .is_none_or(|b| b",)+-*/^&=<>% ".contains(b));
                ends.then_some(Node::Value(Error(code)))
            }
            b'0'..=b'9' | b'.' => {
                while self
                    .text
                    .get(self.at)
                    .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
                {
                    self.at += 1;
                }
                if self.text.get(self.at) == Some(&b'E') {
                    self.at += 1;
                    self.at += usize::from(matches!(self.text.get(self.at), Some(b'+' | b'-')));
                    while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
                        self.at += 1;
                    }
                }
                if self.text.get(self.at) == Some(&b':') {
                    self.at = start;
                    return self.reference(None);
                }
                let text = std::str::from_utf8(&self.text[start..self.at]).ok()?;
                Some(Node::Value(Number(text.parse().ok()?)))
            }
            b'$' => self.reference(None),
            b if b.is_ascii_alphabetic() || b == b'_' => {
                let word = self.word();
                match self.text.get(self.at) {
                    Some(b'(') => {
                        self.at += 1;
                        let mut arguments = Vec::new();
                        if self.take(")") {
                            return Some(Node::Call(word.to_ascii_uppercase(), arguments));
                        }
                        loop {
                            self.space();
                            arguments.push(
                                if matches!(self.text.get(self.at), Some(b',' | b')')) {
                                    Node::Omitted
                                } else {
                                    self.level(0)?
                                },
                            );
                            if self.take(")") {
                                return Some(Node::Call(word.to_ascii_uppercase(), arguments));
                            }
                            self.take(",").then_some(())?;
                        }
                    }
                    Some(b'!') => {
                        self.at += 1;
                        self.reference(Some(word))
                    }
                    Some(b'[') => {
                        let from = self.at;
                        let mut depth = 0;
                        loop {
                            match *self.text.get(self.at)? {
                                b'[' => depth += 1,
                                b']' => depth -= 1,
                                _ => {}
                            }
                            self.at += 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        let inner = std::str::from_utf8(&self.text[from + 1..self.at - 1]).ok()?;
                        Some(Node::Table(word, inner.to_owned()))
                    }
                    _ if word.eq_ignore_ascii_case("TRUE") => Some(Node::Value(Logical(true))),
                    _ if word.eq_ignore_ascii_case("FALSE") => Some(Node::Value(Logical(false))),
                    next => {
                        if next == Some(&b':') || next == Some(&b'$') || parse_cell(&word).is_some()
                        {
                            self.at = start;
                            return self.reference(None);
                        }
                        Some(Node::Name(word))
                    }
                }
            }
            // `[@Qty]` in a table is a cell of its own row.
            b'[' => {
                let end = start + self.text[start..].iter().position(|b| *b == b']')?;
                self.at = end + 1;
                let inner = std::str::from_utf8(&self.text[start + 1..end]).ok()?;
                (!inner.contains('[')).then(|| Node::Table(String::new(), inner.to_owned()))
            }
            _ => None,
        }
    }

    fn word(&mut self) -> String {
        let start = self.at;
        while self
            .text
            .get(self.at)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'.')
        {
            self.at += 1;
        }
        String::from_utf8_lossy(&self.text[start..self.at]).into_owned()
    }

    /// `A1`, `$A$1:B2`, `B:C` or `2:3`, with any dollar signs.
    fn reference(&mut self, sheet: Option<String>) -> Option<Node> {
        let side = |reader: &mut Self| {
            let start = reader.at;
            while reader
                .text
                .get(reader.at)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'$')
            {
                reader.at += 1;
            }
            String::from_utf8_lossy(&reader.text[start..reader.at]).replace('$', "")
        };
        let first = side(self);
        // A name or function after the colon (`A1:INDEX(..)`) is not a plain range.
        let range = self.text.get(self.at) == Some(&b':');
        let last = if range {
            self.at += 1;
            side(self)
        } else {
            first.clone()
        };
        if matches!(
            self.text.get(self.at),
            Some(b'(' | b'[' | b'!' | b':' | b'.')
        ) {
            return None;
        }
        let (a, b) = match (parse_cell(&first), parse_cell(&last)) {
            (Some(a), Some(b)) => (a, b),
            _ => {
                let column = |text: &str| parse_cell(&format!("{text}1")).map(|at| at.1);
                match (first.parse::<u32>(), last.parse::<u32>()) {
                    _ if !range => return None,
                    (Ok(a), Ok(b)) => ((a, 1), (b, COLUMNS)),
                    _ => ((1, column(&first)?), (ROWS, column(&last)?)),
                }
            }
        };
        Some(Node::Reference(
            sheet,
            (a.0.min(b.0), a.1.min(b.1)),
            (a.0.max(b.0), a.1.max(b.1)),
        ))
    }
}

fn read(formula: &str) -> Option<Node> {
    let text = formula.strip_prefix('=').unwrap_or(formula);
    if !text.is_ascii() {
        return None;
    }
    let mut reader = Reader {
        text: text.as_bytes(),
        at: 0,
    };
    let node = reader.level(0)?;
    reader.space();
    (reader.at == text.len()).then_some(node)
}

/// What an expression gives.
#[derive(Clone, Debug, PartialEq)]
enum Got {
    One(Val),
    Area(Area),
    /// Values, row by row.
    Many(usize, Vec<Val>),
}

/// The value a cell shows, or `None` when it shows none that can be relied on.
fn shown(state: &State, sheet: usize, at: At) -> Option<Val> {
    let Some(cell) = state.book.sheets.get(sheet)?.cells.get(&at) else {
        return Some(Empty);
    };
    match &cell.standing {
        Standing::Constant | Standing::Calculated => decoded(cell.value.as_deref()?),
        _ => None,
    }
}

/// A shown value, or `None` for one that is not judged here: also a rounding past the largest number, which Excel keeps on
/// copying though it is no number otherwise.
fn decoded(text: &str) -> Option<Val> {
    if text == "empty" {
        return Some(Empty);
    }
    let (class, rest) = text.split_once(':')?;
    Some(match class {
        "n" => Number(Some(f64::from_bits(u64::from_str_radix(rest, 16).ok()?)).filter(|number| number.is_finite())?),
        "s" => Text(rest.to_owned()),
        "b" => Logical(rest == "1"),
        "e" => Error(rest.parse().ok()?),
        _ => return None,
    })
}

/// What a name stands for. `None` for one with a relative reference, which means another cell in each cell that reads it.
fn read_name(formula: &str) -> Option<Node> {
    let mut words = formula.split(|c: char| !c.is_ascii_alphanumeric() && !"$_.".contains(c));
    let relative = |word: &str| crate::scenario::parse_cell(&word.replace('$', "")).is_some() && word.matches('$').count() < 2;
    if words.any(relative) { None } else { read(formula) }
}

/// A text as a number: plain digits only. `None` for what Excel might read as a date, a percentage or an amount.
fn number_in(text: &str) -> Option<Option<f64>> {
    let text = text.trim();
    if let Ok(number) = text.parse::<f64>()
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || b"+-.".contains(&b))
    {
        return Some(Some(number));
    }
    // Excel reads digits of other scripts too: `=UNICHAR(1635)+0` is 3.
    (!text.chars().any(char::is_numeric)).then_some(None)
}

fn number(value: &Val) -> Option<Result<f64, Val>> {
    Some(match value {
        Empty => Ok(0.0),
        Number(number) => Ok(*number),
        Logical(logical) => Ok(f64::from(u8::from(*logical))),
        Error(_) => Err(value.clone()),
        Text(text) => number_in(text)?.ok_or(VALUE),
    })
}

/// A value as a text, for numbers that are written the same whatever the rules for long ones are.
fn text(value: &Val) -> Option<Result<String, Val>> {
    Some(match value {
        Empty => Ok(String::new()),
        Text(text) => Ok(text.clone()),
        Logical(logical) => Ok(if *logical { "TRUE" } else { "FALSE" }.to_owned()),
        Error(_) => Err(value.clone()),
        Number(number) if number.fract() == 0.0 && number.abs() < 1e9 => {
            Ok(format!("{}", *number as i64))
        }
        Number(_) => return None,
    })
}

/// Whether a number is TRUE: not 0, and not one of the positive numbers below 2^-1026, whose top sixteen bits are 0 too
/// (Excel 16.0.20625, NUM.SUBNORMAL.LOGICAL in docs/semantics/numbers-at-the-edges.md).
fn is_true(number: f64) -> bool {
    number != 0.0 && number.to_bits() >> 48 != 0
}

fn logical(value: &Val) -> Option<Result<bool, Val>> {
    Some(match value {
        Empty => Ok(false),
        Logical(logical) => Ok(*logical),
        Number(number) => Ok(is_true(*number)),
        Error(_) => Err(value.clone()),
        Text(text) if text.eq_ignore_ascii_case("true") => Ok(true),
        Text(text) if text.eq_ignore_ascii_case("false") => Ok(false),
        Text(_) => Err(VALUE),
    })
}

/// Two numbers so close that Excel's fifteen digits decide.
fn close(a: f64, b: f64) -> bool {
    a != b && (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

/// How `a` stands to `b` in Excel's order. `None` for two texts that a language's order decides.
fn order(a: &Val, b: &Val) -> Option<std::cmp::Ordering> {
    use std::cmp::Ordering::Equal;
    let blank = |value: &Val, other: &Val| match (value, other) {
        (Empty, Text(_)) => Text(String::new()),
        (Empty, Logical(_)) => Logical(false),
        (Empty, _) => Number(0.0),
        _ => value.clone(),
    };
    let rank = |value: &Val| match value {
        Number(_) => 0,
        Text(_) => 1,
        _ => 2,
    };
    let (a, b) = (blank(a, b), blank(b, a));
    match (&a, &b) {
        (Number(x), Number(y)) if close(*x, *y) => None,
        (Number(x), Number(y)) => x.partial_cmp(y),
        (Logical(x), Logical(y)) => Some(x.cmp(y)),
        (Text(x), Text(y)) if x.eq_ignore_ascii_case(y) => Some(Equal),
        (Text(x), Text(y)) if x.is_empty() || y.is_empty() => Some(x.len().cmp(&y.len())),
        (Text(x), Text(y))
            if [x, y]
                .iter()
                .all(|text| text.bytes().all(|b| b.is_ascii_alphabetic())) =>
        {
            Some(x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase()))
        }
        // The order of other texts is a language's; that they differ is not.
        (Text(_), Text(_)) => None,
        _ => Some(rank(&a).cmp(&rank(&b))),
    }
}

fn operate(sign: &str, a: &Val, b: &Val) -> Option<Val> {
    for value in [a, b] {
        if let Error(_) = value {
            return Some(value.clone());
        }
    }
    if sign == "&" {
        let (Ok(a), Ok(b)) = (text(a)?, text(b)?) else {
            return None;
        };
        return Some(Text(a + &b));
    }
    if let "=" | "<>" | "<" | ">" | "<=" | ">=" = sign {
        let ordering = match (sign, a, b) {
            ("=" | "<>", Text(x), Text(y)) => {
                if x.eq_ignore_ascii_case(y) {
                    std::cmp::Ordering::Equal
                } else if !(x.is_ascii() && y.is_ascii()) {
                    // Letters with marks, final sigma and characters without width are equal to others in a language.
                    return None;
                } else {
                    std::cmp::Ordering::Less
                }
            }
            _ => order(a, b)?,
        };
        return Some(Logical(match sign {
            "=" => ordering.is_eq(),
            "<>" => ordering.is_ne(),
            "<" => ordering.is_lt(),
            ">" => ordering.is_gt(),
            "<=" => ordering.is_le(),
            _ => ordering.is_ge(),
        }));
    }
    let (a, b) = match (number(a)?, number(b)?) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(error), _) | (_, Err(error)) => return Some(error),
    };
    // A sum of nearly nothing is 0 in the last step of a formula and not within it.
    if sign == "+" && close(a, -b) || sign == "-" && close(a, b) {
        return None;
    }
    let result = match sign {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        "/" if b == 0.0 => return Some(DIV0),
        "/" => a / b,
        "^" if a == 0.0 && b == 0.0 => return Some(NUM),
        "^" if a == 0.0 && b < 0.0 => return Some(DIV0),
        "^" if a < 0.0 && b.fract() != 0.0 => return Some(NUM),
        "^" => a.powf(b),
        _ => return None,
    };
    Some(if result.is_finite() {
        Number(result)
    } else {
        NUM
    })
}

/// Whether a cell meets a criterion of COUNTIF and its relatives.
struct Criterion {
    sign: &'static str,
    value: Val,
}

impl Criterion {
    fn read(value: &Val) -> Option<Criterion> {
        let Text(written) = value else {
            // An empty cell as the criterion counts as 0 in some of these functions only.
            return (!matches!(value, Empty | Error(_))).then(|| Criterion {
                sign: "=",
                value: value.clone(),
            });
        };
        let sign = ["<>", ">=", "<=", "=", ">", "<"]
            .into_iter()
            .find(|sign| written.starts_with(sign));
        let rest = &written[sign.map_or(0, str::len)..];
        let letters = !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphabetic());
        let value = match number_in(rest)? {
            Some(number) => Number(number),
            None if letters && !["true", "false"].contains(&rest.to_ascii_lowercase().as_str()) => {
                Text(rest.to_owned())
            }
            // An empty criterion, a logical and wildcards have rules of their own.
            None => return None,
        };
        Some(Criterion {
            sign: sign.unwrap_or("="),
            value,
        })
    }

    fn holds(&self, cell: &Val) -> Option<bool> {
        let same_kind = match (&self.value, cell) {
            (Number(_), Number(_)) | (Logical(_), Logical(_)) => true,
            // A text that reads as a number equals it here.
            (Number(_), Text(text)) => {
                if number_in(text) != Some(None) {
                    return None;
                }
                false
            }
            (Text(_), Text(_)) => true,
            _ => false,
        };
        if !same_kind {
            return Some(self.sign == "<>");
        }
        match operate(self.sign, cell, &self.value)? {
            Logical(holds) => Some(holds),
            _ => None,
        }
    }
}

/// The evaluation of one formula in one state.
struct Eval<'a> {
    state: &'a State,
    /// The formula's own sheet and cell.
    sheet: usize,
    at: At,
    depth: usize,
    /// The cells the formula's own array fills. To the formula itself they are not what they show.
    own: Area,
}

impl Eval<'_> {
    fn sheet_called(&self, name: &str) -> Option<usize> {
        self.state
            .book
            .sheets
            .iter()
            .position(|sheet| sheet.name.eq_ignore_ascii_case(name))
    }

    /// The last row and column of a sheet that hold anything.
    fn edge(&self, sheet: usize) -> At {
        let cells = &self.state.book.sheets[sheet].cells;
        cells.keys().fold((1, 1), |(row, column), at| {
            (row.max(at.0), column.max(at.1))
        })
    }

    /// A table's cells that `inner`, the text in its brackets, stands for.
    fn table(&self, name: &str, inner: &str) -> Option<Got> {
        let facts = &self.state.facts;
        let table = if name.is_empty() {
            facts
                .tables
                .iter()
                .find(|table| table.area.sheet == self.sheet && table.area.holds(self.at))?
        } else {
            facts
                .tables
                .iter()
                .find(|table| table.name.eq_ignore_ascii_case(name))?
        };
        let (top, left) = table.area.first;
        let (bottom, right) = table.area.last;
        let column = |name: &str| {
            let name = name.trim_matches(['[', ']']);
            let place = table
                .columns
                .iter()
                .position(|held| held.eq_ignore_ascii_case(name))?;
            Some(left + place as u32)
        };
        let data = (top + table.headers, bottom.checked_sub(table.totals)?);
        let area = |rows: (u32, u32), columns: (u32, u32)| {
            (rows.0 <= rows.1).then_some(Got::Area(Area {
                sheet: table.area.sheet,
                first: (rows.0, columns.0),
                last: (rows.1, columns.1),
            }))
        };
        if let Some(name) = inner.strip_prefix('@') {
            let own = table.area.sheet == self.sheet && (data.0..=data.1).contains(&self.at.0);
            let at = column(name)?;
            return own.then(|| area((self.at.0, self.at.0), (at, at)))?;
        }
        match inner {
            "" => area(data, (left, right)),
            "#All" => area((top, bottom), (left, right)),
            "#Headers" if table.headers > 0 => area((top, top), (left, right)),
            "#Totals" if table.totals > 0 => area((bottom, bottom), (left, right)),
            _ if inner.contains('#') || inner.contains(',') => None,
            _ => match inner.split_once("]:[") {
                Some((a, b)) => {
                    let (a, b) = (column(a)?, column(b)?);
                    area(data, (a.min(b), a.max(b)))
                }
                None => {
                    let at = column(inner)?;
                    area(data, (at, at))
                }
            },
        }
    }

    fn get(&mut self, node: &Node) -> Option<Got> {
        self.depth += 1;
        if self.depth > 400 {
            return None;
        }
        Some(match node {
            Node::Value(value) => Got::One(value.clone()),
            Node::Omitted => Got::One(Empty),
            Node::Reference(sheet, first, last) => {
                let sheet = match sheet {
                    Some(name) => self.sheet_called(name)?,
                    None => self.sheet,
                };
                Got::Area(Area {
                    sheet,
                    first: *first,
                    last: *last,
                })
            }
            // Written before the workbook had the name, it stays the function RATE.
            Node::Name(name) if name.eq_ignore_ascii_case("Rate") => return None,
            Node::Name(name) => {
                if let Some((_, formula)) = self
                    .state
                    .facts
                    .names
                    .iter()
                    .find(|(held, _)| held.eq_ignore_ascii_case(name))
                {
                    let node = read_name(formula)?;
                    self.get(&node)?
                } else {
                    self.table(name, "")?
                }
            }
            Node::Table(name, inner) => self.table(name, inner)?,
            Node::Spill(inner) => {
                let Got::Area(area) = self.get(inner)? else {
                    return None;
                };
                if area.first != area.last {
                    return None;
                }
                let cell = self.state.book.sheets[area.sheet].cells.get(&area.first)?;
                if cell.standing != Standing::Calculated {
                    return None;
                }
                let (first, last) = parse_range(cell.spill.as_deref()?)?;
                Got::Area(Area {
                    sheet: area.sheet,
                    first,
                    last,
                })
            }
            Node::Unary(sign, inner) => {
                let inner = self.get(inner)?;
                if *sign == '+' {
                    return Some(inner);
                }
                self.each(&inner, |value| {
                    Some(match number(value)? {
                        Ok(number) => Number(if *sign == '%' {
                            number / 100.0
                        } else {
                            -number
                        }),
                        Err(error) => error,
                    })
                })?
            }
            Node::Binary(sign, a, b) => {
                let (a, b) = (self.get(a)?, self.get(b)?);
                self.pairs(&a, &b, |a, b| operate(sign, a, b))?
            }
            Node::Call(name, arguments) => match self.call(name, arguments)? {
                // No cell holds what is past the largest number.
                Got::One(Number(number)) if !number.is_finite() => Got::One(NUM),
                got => got,
            },
        })
    }

    /// The values of an expression, row by row, and how many stand in a row.
    fn values(&self, got: &Got) -> Option<(usize, Vec<Val>)> {
        Some(match got {
            Got::One(value) => (1, vec![value.clone()]),
            Got::Many(columns, values) => (*columns, values.clone()),
            Got::Area(area) => {
                if area.rows() * area.columns() > 2_000 || area.meets(&self.own) {
                    return None;
                }
                let mut values = Vec::new();
                for row in area.first.0..=area.last.0 {
                    for column in area.first.1..=area.last.1 {
                        values.push(shown(self.state, area.sheet, (row, column))?);
                    }
                }
                (area.columns(), values)
            }
        })
    }

    fn one(&self, got: &Got) -> Option<Val> {
        match self.values(got)? {
            (1, mut values) if values.len() == 1 => values.pop(),
            _ => None,
        }
    }

    fn scalar(&mut self, node: &Node) -> Option<Val> {
        let got = self.get(node)?;
        self.one(&got)
    }

    fn each(&self, got: &Got, work: impl Fn(&Val) -> Option<Val>) -> Option<Got> {
        let (columns, values) = self.values(got)?;
        let values = values.iter().map(work).collect::<Option<Vec<_>>>()?;
        Some(many(columns, values))
    }

    /// Two operands element by element. A single row, column or value is repeated.
    fn pairs(&self, a: &Got, b: &Got, work: impl Fn(&Val, &Val) -> Option<Val>) -> Option<Got> {
        let (a_columns, a) = self.values(a)?;
        let (b_columns, b) = self.values(b)?;
        let (a_rows, b_rows) = (a.len() / a_columns, b.len() / b_columns);
        let (rows, columns) = (a_rows.max(b_rows), a_columns.max(b_columns));
        let pick = |values: &[Val], held: (usize, usize), row: usize, column: usize| {
            let row = if held.0 == 1 { 0 } else { row };
            let column = if held.1 == 1 { 0 } else { column };
            (row < held.0 && column < held.1).then(|| values[row * held.1 + column].clone())
        };
        let mut out = Vec::with_capacity(rows * columns);
        for row in 0..rows {
            for column in 0..columns {
                let x = pick(&a, (a_rows, a_columns), row, column);
                // Past the end of either operand stands #N/A, whatever the other holds there.
                out.push(match (x, pick(&b, (b_rows, b_columns), row, column)) {
                    (Some(x), Some(y)) => work(&x, &y)?,
                    _ => NA,
                });
            }
        }
        Some(many(columns, out))
    }

    /// An area cut to the cells of its sheet that are in use.
    fn used(&self, area: Area) -> Option<Area> {
        let edge = self.edge(area.sheet);
        let last = (
            area.last.0.min(edge.0.max(area.first.0)),
            area.last.1.min(edge.1.max(area.first.1)),
        );
        Some(Area { last, ..area })
    }

    /// The numbers that SUM and its relatives take from their arguments, or the first error.
    fn numbers(&mut self, arguments: &[Node]) -> Option<Result<Vec<f64>, Val>> {
        let mut out = Vec::new();
        for argument in arguments {
            match self.get(argument)? {
                Got::One(value) => match number(&value)? {
                    Ok(number) => out.push(number),
                    Err(error) => return Some(Err(error)),
                },
                got => {
                    let got = if let Got::Area(area) = got {
                        Got::Area(self.used(area)?)
                    } else {
                        got
                    };
                    for value in self.values(&got)?.1 {
                        match value {
                            Number(number) => out.push(number),
                            Error(_) => return Some(Err(value)),
                            _ => {}
                        }
                    }
                }
            }
        }
        Some(Ok(out))
    }

    /// The cells an exact lookup finds `wanted` in: the first place.
    fn find(&self, wanted: &Val, values: &[Val]) -> Option<Option<usize>> {
        if let Text(text) = wanted
            && text.contains(['*', '?', '~'])
        {
            return None;
        }
        for (place, value) in values.iter().enumerate() {
            let same = match (wanted, value) {
                (Number(a), Number(b)) if close(*a, *b) => return None,
                (Number(a), Number(b)) => a == b,
                (Text(a), Text(b)) if !(a.is_ascii() && b.is_ascii()) && a != b => return None,
                (Text(a), Text(b)) => a.eq_ignore_ascii_case(b),
                (Logical(a), Logical(b)) => a == b,
                _ => false,
            };
            if same {
                return Some(Some(place));
            }
        }
        Some(None)
    }

    /// A value as a place or a count, from `least` up.
    fn whole(&mut self, node: &Node) -> Option<Result<i64, Val>> {
        let value = self.scalar(node)?;
        Some(number(&value)?.map(|number| number.floor() as i64))
    }

    /// The ranges and criteria of SUMIFS and its relatives as one yes or no for each cell.
    fn meets(&mut self, pairs: &[Node], count: usize, columns: usize) -> Option<Vec<bool>> {
        let mut out = vec![true; count];
        for pair in pairs.chunks(2) {
            let [range, criterion] = pair else {
                return None;
            };
            let range @ Got::Area(_) = self.get(range)? else {
                return None;
            };
            let criterion = Criterion::read(&self.scalar(criterion)?)?;
            let (held, values) = self.values(&range)?;
            if held != columns || values.len() != count {
                return None;
            }
            for (met, value) in out.iter_mut().zip(&values) {
                *met &= criterion.holds(value)?;
            }
        }
        Some(out)
    }

    fn call(&mut self, name: &str, arguments: &[Node]) -> Option<Got> {
        // Errors among plain arguments win, from the left; each function below reads its own.
        macro_rules! ok {
            ($result:expr) => {
                match $result {
                    Ok(value) => value,
                    Err(error) => return Some(Got::One(error)),
                }
            };
        }
        let value = match (name, arguments) {
            ("SUM", _) => Number(ok!(self.numbers(arguments)?).iter().sum()),
            ("PRODUCT", _) => {
                let numbers = ok!(self.numbers(arguments)?);
                if numbers.is_empty() {
                    Number(0.0)
                } else {
                    finite(numbers.iter().product())
                }
            }
            ("SUMPRODUCT", [one]) => {
                let got = self.get(one)?;
                let mut sum = 0.0;
                for value in self.values(&got)?.1 {
                    match value {
                        Number(number) => sum += number,
                        Error(_) => return Some(Got::One(value)),
                        _ => {}
                    }
                }
                Number(sum)
            }
            ("MAX" | "MIN", _) => {
                let numbers = ok!(self.numbers(arguments)?);
                let pick = if name == "MAX" { f64::max } else { f64::min };
                Number(numbers.into_iter().reduce(pick).unwrap_or(0.0))
            }
            ("AVERAGE" | "MEDIAN", _) => {
                let mut numbers = ok!(self.numbers(arguments)?);
                if numbers.is_empty() {
                    return Some(Got::One(if name == "AVERAGE" { DIV0 } else { NUM }));
                }
                if name == "AVERAGE" {
                    Number(numbers.iter().sum::<f64>() / numbers.len() as f64)
                } else {
                    numbers.sort_by(f64::total_cmp);
                    let half = numbers.len() / 2;
                    Number(if numbers.len() % 2 == 1 {
                        numbers[half]
                    } else {
                        (numbers[half - 1] + numbers[half]) / 2.0
                    })
                }
            }
            ("LARGE", [range, place]) => {
                let mut numbers = ok!(self.numbers(std::slice::from_ref(range))?);
                let place = ok!(self.whole(place)?);
                numbers.sort_by(|a, b| b.total_cmp(a));
                usize::try_from(place - 1)
                    .ok()
                    .and_then(|at| numbers.get(at))
                    .map_or(NUM, |number| Number(*number))
            }
            ("COUNT" | "COUNTA", _) => {
                let mut count = 0;
                for argument in arguments {
                    let got = match self.get(argument)? {
                        Got::Area(area) => Got::Area(self.used(area)?),
                        // What COUNT makes of a text written in it has rules of its own.
                        Got::One(Text(_)) if name == "COUNT" => return None,
                        got => got,
                    };
                    let single = matches!(got, Got::One(_));
                    count += (self.values(&got)?.1.iter())
                        .filter(|value| match value {
                            Number(_) => true,
                            Empty => single,
                            Logical(_) => single || name == "COUNTA",
                            _ => name == "COUNTA",
                        })
                        .count();
                }
                Number(count as f64)
            }
            ("SUBTOTAL", [kind, ranges @ ..]) => {
                let kind = ok!(self.whole(kind)?);
                let every = kind > 100;
                let mut filled = 0;
                let mut numbers = Vec::new();
                for range in ranges {
                    let Got::Area(area) = self.get(range)? else {
                        return None;
                    };
                    let area = self.used(area)?;
                    for row in area.first.0..=area.last.0 {
                        let hidden = self
                            .state
                            .facts
                            .hidden
                            .iter()
                            .find(|held| (held.0, held.1) == (area.sheet, row));
                        if hidden.is_some_and(|(_, _, filtered)| *filtered || every) {
                            continue;
                        }
                        for column in area.first.1..=area.last.1 {
                            let cell = self.state.book.sheets[area.sheet].cells.get(&(row, column));
                            let nested = |cell: &str| {
                                cell.contains("SUBTOTAL(") || cell.contains("AGGREGATE(")
                            };
                            if cell
                                .and_then(|cell| cell.formula.as_deref())
                                .is_some_and(nested)
                            {
                                return None;
                            }
                            // The other cells of an array that subtotals are left out too.
                            if cell.is_some_and(|cell| cell.anchor.is_some()) {
                                return None;
                            }
                            let value = shown(self.state, area.sheet, (row, column))?;
                            filled += usize::from(value != Val::Empty);
                            match value {
                                Number(number) => numbers.push(number),
                                Error(_) if matches!(kind % 100, 2 | 3) => {}
                                error @ Error(_) => return Some(Got::One(error)),
                                _ => {}
                            }
                        }
                    }
                }
                match kind % 100 {
                    2 => Number(numbers.len() as f64),
                    3 => Number(filled as f64),
                    4 => Number(numbers.into_iter().reduce(f64::max).unwrap_or(0.0)),
                    9 => Number(numbers.iter().sum()),
                    _ => return None,
                }
            }
            ("SUMIF" | "AVERAGEIF" | "COUNTIF", [range, criterion, rest @ ..]) => {
                let Got::Area(area) = self.get(range)? else {
                    return None;
                };
                let area = self.used(area)?;
                let criterion = Criterion::read(&self.scalar(criterion)?)?;
                let (columns, tested) = self.values(&Got::Area(area))?;
                let taken = match rest {
                    [] => tested.clone(),
                    [taken] if name != "COUNTIF" => {
                        // The range summed has the size of the range tested, whatever is written.
                        let Got::Area(taken) = self.get(taken)? else {
                            return None;
                        };
                        let last = (
                            taken.first.0 + area.rows() as u32 - 1,
                            taken.first.1 + area.columns() as u32 - 1,
                        );
                        let (held, values) = self.values(&Got::Area(Area { last, ..taken }))?;
                        (held == columns).then_some(values)?
                    }
                    _ => return None,
                };
                let mut numbers = Vec::new();
                let mut met = 0;
                for (test, value) in tested.iter().zip(&taken) {
                    if criterion.holds(test)? {
                        met += 1;
                        match value {
                            Number(number) => numbers.push(*number),
                            Error(_) if name != "COUNTIF" => return Some(Got::One(value.clone())),
                            _ => {}
                        }
                    }
                }
                match name {
                    // Cells beyond the last used one meet `<>`.
                    "COUNTIF" if criterion.sign == "<>" => return None,
                    "COUNTIF" => Number(f64::from(met)),
                    "SUMIF" => Number(numbers.iter().sum()),
                    _ if numbers.is_empty() => DIV0,
                    _ => Number(numbers.iter().sum::<f64>() / numbers.len() as f64),
                }
            }
            ("SUMIFS" | "MAXIFS", [taken, pairs @ ..]) => {
                let taken @ Got::Area(_) = self.get(taken)? else {
                    return None;
                };
                let (columns, values) = self.values(&taken)?;
                let met = self.meets(pairs, values.len(), columns)?;
                let mut numbers = Vec::new();
                for (value, _) in values.iter().zip(met).filter(|(_, met)| *met) {
                    match value {
                        Number(number) => numbers.push(*number),
                        Error(_) => return Some(Got::One(value.clone())),
                        _ => {}
                    }
                }
                if name == "SUMIFS" {
                    Number(numbers.iter().sum())
                } else {
                    Number(numbers.into_iter().reduce(f64::max).unwrap_or(0.0))
                }
            }
            ("IF", [test, rest @ ..]) if rest.len() <= 2 && !rest.is_empty() => {
                // A test that is an array, of one value too, gives an array as large as the largest of the three.
                if matches!(self.get(test)?, Got::Many(..)) {
                    return None;
                }
                let test = self.scalar(test)?;
                return match ok!(logical(&test)?) {
                    true => self.get(&rest[0]),
                    false => rest
                        .get(1)
                        .map_or(Some(Got::One(Logical(false))), |node| self.get(node)),
                };
            }
            ("IFERROR" | "IFNA", [first, other]) => {
                let value = self.scalar(first)?;
                let caught = if name == "IFNA" {
                    value == NA
                } else {
                    matches!(value, Error(_))
                };
                // The larger of two arrays gives the result its size.
                let other_values = self.get(other).and_then(|got| self.values(&got));
                if !caught && other_values.is_none_or(|(_, values)| values.len() > 1) {
                    return None;
                }
                // Which of two references comes back is not told apart here.
                if caught { self.scalar(other)? } else { value }
            }
            ("INFO", [one]) if !self.state.book.manual && !self.state.tables_wait => {
                match self.scalar(one)? {
                    Text(what) if what.eq_ignore_ascii_case("recalc") => {
                        Text("Automatic".to_owned())
                    }
                    _ => return None,
                }
            }
            ("NOT", [one]) => {
                let value = self.scalar(one)?;
                Logical(!ok!(logical(&value)?))
            }
            ("AND" | "OR", _) => {
                let mut held = Vec::new();
                for argument in arguments {
                    match self.get(argument)? {
                        Got::One(Text(_)) => return None,
                        Got::One(value) => held.push(ok!(logical(&value)?)),
                        got => {
                            for value in self.values(&got)?.1 {
                                match value {
                                    Number(number) => held.push(is_true(number)),
                                    Logical(logical) => held.push(logical),
                                    Error(_) => return Some(Got::One(value)),
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                match held.is_empty() {
                    true => VALUE,
                    false if name == "AND" => Logical(held.iter().all(|one| *one)),
                    false => Logical(held.iter().any(|one| *one)),
                }
            }
            ("CHOOSE", [place, choices @ ..]) => {
                let place = ok!(self.whole(place)?);
                return match usize::try_from(place - 1)
                    .ok()
                    .and_then(|at| choices.get(at))
                {
                    Some(node) => self.get(node),
                    None => Some(Got::One(VALUE)),
                };
            }
            ("ROWS" | "COLUMNS", [one]) => match self.get(one)? {
                Got::Area(area) => Number(if name == "ROWS" {
                    area.rows()
                } else {
                    area.columns()
                } as f64),
                _ => return None,
            },
            ("ROW" | "COLUMN", _) => {
                let at = match arguments {
                    [] => self.at,
                    [one] => match self.get(one)? {
                        Got::Area(area) if area.first == area.last => area.first,
                        _ => return None,
                    },
                    _ => return None,
                };
                Number(f64::from(if name == "ROW" { at.0 } else { at.1 }))
            }
            ("INDEX", [range, row, rest @ ..]) if rest.len() < 2 => {
                let Got::Area(area) = self.get(range)? else {
                    return None;
                };
                let (rows, columns) = (area.rows() as i64, area.columns() as i64);
                let row = ok!(self.whole(row)?);
                let (row, column) = match rest {
                    [column] => (row, ok!(self.whole(column)?)),
                    _ if rows == 1 => (1, row),
                    _ if columns == 1 => (row, 1),
                    _ => return None,
                };
                if row < 0 || column < 0 || row > rows || column > columns {
                    return Some(Got::One(if row < 0 || column < 0 { VALUE } else { REF }));
                }
                if row == 0 || column == 0 {
                    return None;
                }
                let at = (
                    area.first.0 + row as u32 - 1,
                    area.first.1 + column as u32 - 1,
                );
                return Some(Got::Area(Area {
                    sheet: area.sheet,
                    first: at,
                    last: at,
                }));
            }
            ("OFFSET", [from, rows, columns, size @ ..]) if size.len() != 1 && size.len() <= 2 => {
                let Got::Area(area) = self.get(from)? else {
                    return None;
                };
                let (rows, columns) = (ok!(self.whole(rows)?), ok!(self.whole(columns)?));
                let (height, width) = match size {
                    [height, width] => {
                        // A size between 0 and 1 is one of two cells, up or to the left.
                        for size in [height, width] {
                            match self.scalar(size)? {
                                Number(size) if size != 0.0 && size.abs() < 1.0 => return None,
                                Text(_) => return None,
                                _ => {}
                            }
                        }
                        (ok!(self.whole(height)?), ok!(self.whole(width)?))
                    }
                    _ => (area.rows() as i64, area.columns() as i64),
                };
                let first = (
                    i64::from(area.first.0) + rows,
                    i64::from(area.first.1) + columns,
                );
                if height <= 0 || width <= 0 {
                    // A negative size runs the other way; 0 is no reference.
                    return (height == 0 || width == 0).then_some(Got::One(REF));
                }
                let last = (first.0 + height - 1, first.1 + width - 1);
                if first.0 < 1
                    || first.1 < 1
                    || last.0 > i64::from(ROWS)
                    || last.1 > i64::from(COLUMNS)
                {
                    return Some(Got::One(REF));
                }
                let at = |(row, column): (i64, i64)| (row as u32, column as u32);
                return Some(Got::Area(Area {
                    sheet: area.sheet,
                    first: at(first),
                    last: at(last),
                }));
            }
            ("INDIRECT", [one]) => {
                let value = self.scalar(one)?;
                let written = ok!(text(&value)?);
                let area = match (parse_cell(&written), parse_range(&written)) {
                    (Some(at), _) => (at, at),
                    (_, Some(area)) => area,
                    // A letter with no usable row (`A0`, `A-1`, `Ab`): a name could still be called so.
                    _ => return None,
                };
                return Some(Got::Area(Area {
                    sheet: self.sheet,
                    first: area.0,
                    last: area.1,
                }));
            }
            ("MATCH" | "XMATCH", [wanted, range, kind @ ..]) => {
                let exact = match (name, kind) {
                    ("XMATCH", []) => true,
                    ("MATCH", [Node::Value(Number(kind))]) => *kind == 0.0,
                    _ => false,
                };
                let wanted = self.scalar(wanted)?;
                let Got::Area(area) = self.get(range)? else {
                    return None;
                };
                if !exact || wanted == Empty || area.rows() > 1 && area.columns() > 1 {
                    return None;
                }
                if let Error(_) = wanted {
                    return Some(Got::One(wanted));
                }
                let area = self.used(area)?;
                let values = self.values(&Got::Area(area))?.1;
                self.find(&wanted, &values)?
                    .map_or(NA, |place| Number(place as f64 + 1.0))
            }
            ("VLOOKUP", [wanted, range, column, Node::Value(Logical(false))]) => {
                let wanted = self.scalar(wanted)?;
                let Got::Area(area) = self.get(range)? else {
                    return None;
                };
                let column = ok!(self.whole(column)?);
                if let Error(_) = wanted {
                    return Some(Got::One(wanted));
                }
                if wanted == Empty || column < 1 || column > area.columns() as i64 {
                    return None;
                }
                let first = Area {
                    last: (area.last.0, area.first.1),
                    ..area
                };
                let values = self.values(&Got::Area(first))?.1;
                match self.find(&wanted, &values)? {
                    None => NA,
                    Some(place) => shown(
                        self.state,
                        area.sheet,
                        (
                            area.first.0 + place as u32,
                            area.first.1 + column as u32 - 1,
                        ),
                    )?,
                }
            }
            ("XLOOKUP", [wanted, range, taken, rest @ ..]) if rest.len() < 2 => {
                let wanted = self.scalar(wanted)?;
                let (Got::Area(range), Got::Area(taken)) = (self.get(range)?, self.get(taken)?)
                else {
                    return None;
                };
                let alike =
                    range.columns() == 1 && taken.columns() == 1 && range.rows() == taken.rows();
                if !alike || matches!(wanted, Empty | Error(_)) {
                    return None;
                }
                let values = self.values(&Got::Area(range))?.1;
                match (self.find(&wanted, &values)?, rest) {
                    (Some(place), _) => shown(
                        self.state,
                        taken.sheet,
                        (taken.first.0 + place as u32, taken.first.1),
                    )?,
                    (None, [other]) => self.scalar(other)?,
                    (None, _) => NA,
                }
            }
            ("N", [one]) => match self.scalar(one)? {
                value @ (Number(_) | Error(_)) => value,
                Logical(logical) => Number(f64::from(u8::from(logical))),
                _ => Number(0.0),
            },
            ("ISBLANK", [one]) => Logical(self.scalar(one)? == Empty),
            ("ISERROR", [one]) => Logical(matches!(self.scalar(one)?, Error(_))),
            ("ISNUMBER", [one]) => {
                let got = self.get(one)?;
                return self.each(&got, |value| Some(Logical(matches!(value, Number(_)))));
            }
            ("ISFORMULA", [one]) => match self.get(one)? {
                Got::Area(area) if area.first == area.last => {
                    let cell = self.state.book.sheets[area.sheet].cells.get(&area.first);
                    // A cell that an array fills counts as one or not by the kind of array.
                    let fixed = self
                        .state
                        .facts
                        .fixed
                        .iter()
                        .any(|held| held.sheet == area.sheet && held.holds(area.first));
                    if fixed || cell.is_some_and(|cell| cell.anchor.is_some()) {
                        return None;
                    }
                    Logical(cell.is_some_and(|cell| cell.holds_formula))
                }
                _ => return None,
            },
            ("SEQUENCE", [rows, rest @ ..]) if rest.len() < 2 => {
                let rows = ok!(self.whole(rows)?);
                let columns = match rest {
                    [columns] => ok!(self.whole(columns)?),
                    _ => 1,
                };
                if rows < 1 || columns < 1 || rows * columns > 2_000 {
                    return None;
                }
                return Some(many(
                    columns as usize,
                    (1..=rows * columns).map(|n| Number(n as f64)).collect(),
                ));
            }
            ("TRANSPOSE", [one]) => {
                let got = self.get(one)?;
                let (columns, values) = self.values(&got)?;
                // One blank cell gives 0 (Excel 16.0.20625, lookup r3b).
                if let [Empty] = values[..] {
                    return Some(Got::One(Number(0.0)));
                }
                let rows = values.len() / columns;
                let turned =
                    (0..columns).flat_map(|column| (0..rows).map(move |row| (row, column)));
                return Some(many(
                    rows,
                    turned
                        .map(|(row, column)| values[row * columns + column].clone())
                        .collect(),
                ));
            }
            _ => return None,
        };
        Some(Got::One(value))
    }
}

fn many(columns: usize, mut values: Vec<Val>) -> Got {
    if values.len() == 1 {
        Got::One(values.remove(0))
    } else {
        Got::Many(columns, values)
    }
}

fn finite(number: f64) -> Val {
    if number.is_finite() {
        Number(number)
    } else {
        NUM
    }
}

fn same(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Number(a), Number(b)) => (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())),
        // Which of several errors wins depends on the order a function reads its arguments in.
        (Error(_), Error(_)) => true,
        // An empty cell read by a formula shows as 0.
        (Empty, Number(b)) => *b == 0.0,
        _ => a == b,
    }
}

/// Whether iteration takes one value for the other: FALSE for 0. The passes end then, and a formula calculated before
/// the circle it reads shows what the circle had, until the next calculation (Excel 16.0.20625, 25 December 2026,
/// dc-v3ikr.62).
fn no_change(a: &Val, b: &Val) -> bool {
    let number = |value: &Val| match value {
        Number(number) => Some(*number),
        Logical(value) => Some(f64::from(u8::from(*value))),
        Empty => Some(0.0),
        _ => None,
    };
    number(a).is_some_and(|a| number(b) == Some(a))
}

/// Whether the values of a state can be judged by themselves: nothing waits, turns in a circle, or rounds.
pub(crate) fn settled(state: &State) -> bool {
    let refused = |cell: &crate::scenario::DnaCell| {
        matches!(cell.standing, crate::scenario::Standing::Refused(_))
    };
    let sheets = &state.book.sheets;
    // The cells on a circle are left out one by one.
    (!state.circular
        || !state.circle.is_empty()
            // While circles are iterated a formula before the circle shows what the pass before the last one gave
            // (Excel 20729, engine cases array-own-cells-iterated and circle-spill-readers).
            && !state.iterates
            && !(sheets.iter().flat_map(|sheet| sheet.cells.values())).any(refused))
        && !state.displayed_precision
        && state.trouble.is_none()
}

/// The first formula of `state` whose value is not what its text says, with both values, and how many were
/// judged. `kind` is the function or operator the formula is made of.
///
/// With `only`, the formulas in these cells alone, which were calculated just now from what the other cells show,
/// also where that is out of date.
pub(crate) fn unexplained(
    state: &State,
    only: Option<&[Area]>,
) -> (usize, Option<(String, String)>) {
    let mut judged = 0;
    for (index, sheet) in state.book.sheets.iter().enumerate() {
        for (at, cell) in &sheet.cells {
            let Some(formula) = cell
                .formula
                .as_deref()
                .filter(|_| match (&cell.standing, only) {
                    (Standing::Calculated, None) => !state.circle.contains(&(index, *at)),
                    (Standing::Calculated | Standing::Held(_), Some(only)) => {
                        (only.iter()).any(|area| area.sheet == index && area.holds(*at))
                    }
                    _ => false,
                })
            else {
                continue;
            };
            let fixed = state
                .facts
                .fixed
                .iter()
                .any(|area| area.sheet == index && area.holds(*at));
            let held = cell.value.as_deref().and_then(decoded);
            let Some(held) = held.filter(|held| !fixed && *held != Error(2045)) else {
                continue;
            };
            // A formula that names a sheet the workbook had not when it was entered keeps #REF!, where Excel asks for a
            // file.
            if held == REF && formula.contains('!') {
                continue;
            }
            let area = cell
                .spill
                .as_deref()
                .and_then(parse_range)
                .unwrap_or((*at, *at));
            let area = Area {
                sheet: index,
                first: area.0,
                last: area.1,
            };
            let mut eval = Eval {
                state,
                sheet: index,
                at: *at,
                depth: 0,
                own: area,
            };
            let wanted = read(formula).and_then(|node| eval.get(&node));
            let Some((columns, values)) = wanted.and_then(|wanted| eval.values(&wanted)) else {
                continue;
            };
            judged += 1;
            let tell = |at: At, held: &Val, wanted: &Val| {
                let detail = format!(
                    "{}!{} {formula} shows {held:?}, not {wanted:?}",
                    sheet.name,
                    crate::scenario::cell_name(at)
                );
                (super::case::shape(formula), detail)
            };
            // A formula of the kind that takes one value where an array stands shows the `@` it does so with, so
            // what is read here is an array that spills.
            if (area.columns(), area.rows() * area.columns()) != (columns, values.len()) {
                let detail = format!(
                    "{} spills over {:?}, not {columns} columns of {}",
                    tell(*at, &held, &values[0]).1,
                    cell.spill,
                    values.len()
                );
                return (judged, Some((super::case::shape(formula), detail)));
            }
            for (place, wanted) in values.iter().enumerate() {
                let to = (
                    at.0 + (place / columns) as u32,
                    at.1 + (place % columns) as u32,
                );
                let held = sheet
                    .cells
                    .get(&to)
                    .and_then(|cell| cell.value.as_deref())
                    .and_then(decoded);
                match held {
                    Some(held)
                        if !same(wanted, &held)
                            && !(state.circular && no_change(wanted, &held)) =>
                    {
                        return (judged, Some(tell(to, &held, wanted)));
                    }
                    _ => {}
                }
            }
        }
    }
    (judged, None)
}

/// Where a step puts a cell: `None` when the cell is gone, or it cannot be said.
pub(crate) type Moves<'a> = dyn Fn(usize, At) -> Option<(usize, At)> + 'a;

/// Functions that a cell's place does not enter, nor blank cells in the ranges they read.
const PLACELESS: [&str; 16] = [
    "SUM", "COUNT", "COUNTA", "MAX", "MIN", "AVERAGE", "PRODUCT", "MEDIAN", "IF", "IFERROR",
    "IFNA", "AND", "OR", "NOT", "N", "ISBLANK",
];

/// The areas a formula of only [`PLACELESS`] functions reads, each with whether its size does not matter, as an
/// `argument` of a function that takes numbers together; `None` for any other formula.
fn areas(
    eval: &mut Eval,
    node: &Node,
    rigid: bool,
    argument: bool,
    out: &mut Vec<(Area, bool)>,
) -> Option<()> {
    match node {
        Node::Value(_) | Node::Omitted => {}
        // Cells cut from a table leave it where it is, and so what is read by its name.
        Node::Table(..) if rigid => return None,
        // A row inserted at the head of a table is a row of the table.
        Node::Table(..) if !argument => return None,
        Node::Reference(..) | Node::Table(..) => match eval.get(node)? {
            Got::Area(area) => out.push((area, argument)),
            _ => return None,
        },
        Node::Name(name) => {
            let names = &eval.state.facts.names;
            match names
                .iter()
                .find(|(held, _)| held.eq_ignore_ascii_case(name))
                .cloned()
            {
                Some((_, formula)) => areas(eval, &read_name(&formula)?, rigid, argument, out)?,
                None if rigid => return None,
                None => match eval.table(name, "")? {
                    Got::Area(area) => out.push((area, argument)),
                    _ => return None,
                },
            }
        }
        Node::Spill(_) => return None,
        Node::Unary(_, inner) => areas(eval, inner, rigid, false, out)?,
        Node::Binary(_, a, b) => {
            areas(eval, a, rigid, false, out)?;
            areas(eval, b, rigid, false, out)?;
        }
        Node::Call(name, arguments) => {
            if !PLACELESS.contains(&name.as_str()) {
                return None;
            }
            let together = !matches!(
                name.as_str(),
                "IF" | "IFERROR" | "IFNA" | "NOT" | "N" | "ISBLANK"
            );
            for argument in arguments {
                areas(eval, argument, rigid, together, out)?;
            }
        }
    }
    Some(())
}

/// The first formula whose value a step changed although every cell it reads kept its value and only moved: its
/// references did not follow. `moves` tells where the step put each cell; with `rigid`, no range it reads may
/// change its size, else only those of which the size does not matter. The number of formulas judged comes first.
pub(crate) fn unkept(
    before: &State,
    after: &State,
    moves: &Moves,
    rigid: bool,
) -> (usize, Option<(String, String)>) {
    let mut judged = 0;
    for (index, sheet) in before.book.sheets.iter().enumerate() {
        'cells: for (at, cell) in &sheet.cells {
            let Some(formula) = cell
                .formula
                .as_deref()
                .filter(|_| cell.standing == Standing::Calculated)
            else {
                continue;
            };
            let fixed = before
                .facts
                .fixed
                .iter()
                .any(|area| area.sheet == index && area.holds(*at));
            let (Some(value), Some((to_sheet, to)), None, false) =
                (&cell.value, moves(index, *at), &cell.spill, fixed)
            else {
                continue;
            };
            // An array that did not fit may fit where it has moved to.
            if decoded(value) == Some(Error(2045)) {
                continue;
            }
            let own = Area {
                sheet: index,
                first: *at,
                last: *at,
            };
            let mut eval = Eval {
                state: before,
                sheet: index,
                at: *at,
                depth: 0,
                own,
            };
            let mut read_areas = Vec::new();
            let Some(()) = read(formula)
                .and_then(|node| areas(&mut eval, &node, rigid, false, &mut read_areas))
            else {
                continue;
            };
            for (area, any_size) in &read_areas {
                let (Some(first), Some(last)) =
                    (moves(area.sheet, area.first), moves(area.sheet, area.last))
                else {
                    continue 'cells;
                };
                let hull = Area {
                    sheet: first.0,
                    first: first.1,
                    last: last.1,
                };
                if last.0 != first.0 || hull.last.0 < hull.first.0 || hull.last.1 < hull.first.1 {
                    continue 'cells;
                }
                if (rigid || !any_size)
                    && (hull.rows(), hull.columns()) != (area.rows(), area.columns())
                {
                    continue 'cells;
                }
                let content = |state: &State, area: &Area| -> Option<Vec<(At, Val)>> {
                    let cells = state
                        .book
                        .sheets
                        .get(area.sheet)?
                        .cells
                        .keys()
                        .filter(|at| area.holds(**at));
                    cells
                        .map(|at| Some((*at, shown(state, area.sheet, *at)?)))
                        .collect()
                };
                let (Some(was), Some(is)) = (content(before, area), content(after, &hull)) else {
                    continue 'cells;
                };
                let was: Option<Vec<_>> = (was.into_iter())
                    .map(|(at, value)| {
                        moves(area.sheet, at)
                            .filter(|to| to.0 == hull.sheet)
                            .map(|to| (to.1, value))
                    })
                    .collect();
                let Some(mut was) = was else { continue 'cells };
                was.sort_by_key(|(at, _)| *at);
                if was != is {
                    continue 'cells;
                }
            }
            let Some(now) = after
                .book
                .sheets
                .get(to_sheet)
                .and_then(|sheet| sheet.cells.get(&to))
            else {
                continue;
            };
            if now.standing != Standing::Calculated {
                continue;
            }
            judged += 1;
            let same_value = match (decoded(value), now.value.as_deref().and_then(decoded)) {
                (Some(a), Some(b)) => same(&a, &b),
                _ => true,
            };
            if !same_value {
                let detail = format!(
                    "{}!{} {formula} shows {value}, and moved to {} as {} it shows {:?}, though what it reads kept its values",
                    sheet.name,
                    crate::scenario::cell_name(*at),
                    crate::scenario::cell_name(to),
                    now.formula.as_deref().unwrap_or_default(),
                    now.value
                );
                return (judged, Some((super::case::shape(formula), detail)));
            }
        }
    }
    (judged, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A number is FALSE while its top sixteen bits are 0: 0 and the positive numbers below 2^-1026 (Excel 16.0.20625,
    /// NUM.SUBNORMAL.LOGICAL in docs/semantics/numbers-at-the-edges.md).
    #[test]
    fn a_number_is_true_from_two_to_the_minus_1026() {
        use super::super::{case::Case, properties::{Property, check}};
        for (formula, truth) in [
            ("=1.0625*2^-1022-2^-1022", true),
            ("=(1.0625-2^-52)*2^-1022-2^-1022", false),
            ("=2^-1022-(1.0625-2^-52)*2^-1022", true),
            ("=0*1", false),
        ] {
            let cells = serde_json::json!({"B1": formula, "C1": "=IF(B1,1,0)", "C2": "=NOT(B1)", "C3": "=AND(B1)", "C4": "=OR(B1)",
                "C5": "=AND(B1:B2)", "C6": "=OR(B1:B2)"});
            let case = serde_json::json!({"workbook": {"sheets": [{"name": "Grid", "cells": cells}]}, "steps": []});
            let checked = check(&Case::read(&case).expect("a case"), &[Property::Explained]);
            let failures: Vec<_> = checked.failures.iter().map(|failure| &failure.detail).collect();
            assert!(failures.is_empty(), "{formula}: {failures:?}");
            assert!(checked.compared >= 6, "{formula}: {}", checked.compared);
            let shown = checked.states[0].book.sheets[0].cells[&(1, 3)].value.as_deref().and_then(decoded);
            assert_eq!(shown, Some(Number(f64::from(u8::from(truth)))), "{formula}");
        }
    }

    #[test]
    fn formulas_read_as_excel_reads_them() {
        let reads = |text: &str| read(text).is_some();
        for text in [
            "=1+2*3",
            "=-A1^2",
            "=SUM(A1:$B$2,'My S'!C3)",
            "=Stock[[Qty]:[Price]]",
            "=SUM(B:B,2:3)",
            "=B2#*2",
            "=IF(A1,,2)",
            "=1E+10",
        ] {
            assert!(reads(text), "{text}");
        }
        for text in [
            "=@A1:A3",
            "=SUM(A1:INDEX(B1:B3,2))",
            "=SUM(S:Data!A1)",
            "=(A1,B2)",
            "=A1 B2",
            "={1,2}",
        ] {
            assert!(!reads(text), "{text}");
        }
    }

    /// ROUND can give a number past the largest one that Excel keeps on copying (16.0.20729, engine case
    /// ms-dbedit-fullfirst). What reads it is not judged here.
    /// A name with a relative reference reads another cell in each cell, and digits of other scripts are numbers.
    #[test]
    fn relative_names_and_digits_of_other_scripts_are_left_out() {
        use super::super::{case::Case, properties::{Property, check}};
        let failures = |steps: serde_json::Value, target: &str| {
            let case = serde_json::json!({"steps": steps, "workbook": {
                "names": [{"name": "Diagonal", "refers_to": target}],
                "sheets": [{"name": "Grid", "cells": {"A1": "=Diagonal", "B2": 1, "D1": 1635, "E1": "=UNICHAR(D1)", "F1": "=E1+0"}}],
            }});
            let properties = [Property::Explained, Property::ThereAndBack];
            let checked = check(&Case::read(&case).expect("a case"), &properties);
            checked.failures.into_iter().map(|failure| failure.detail).collect::<Vec<_>>()
        };
        for target in ["=Grid!B2", "=Grid!$B2", "=Grid!$B$2"] {
            assert!(failures(serde_json::json!([["copy", "Grid!A1", "Grid!B1"]]), target).is_empty(), "{target}");
        }
    }

    #[test]
    fn what_reads_a_rounding_past_the_largest_number_is_left_out() {
        use super::super::{case::Case, properties::{Property, check}};
        for reader in ["=IFERROR(C2,42)", "=C2", "=IF(TRUE,C2)", "=IFNA(C2,1)", "=C2=C2"] {
            for (formula, judged) in [("=ROUND(7E+307*2,-308)", true), ("=10^309", true), ("=ROUND(8E+307*2,-308)", false)] {
                let cells = serde_json::json!({"C2": formula, "D3": reader});
                let case = serde_json::json!({"workbook": {"sheets": [{"name": "Grid", "cells": cells}]}, "steps": []});
                let alone = serde_json::json!({"workbook": {"sheets": [{"name": "Grid", "cells": {"C2": formula}}]}, "steps": []});
                let checked = |case| check(&Case::read(case).expect("a case"), &[Property::Explained]);
                let (both, alone) = (checked(&case), checked(&alone));
                let failures: Vec<_> = both.failures.iter().map(|failure| &failure.detail).collect();
                assert!(failures.is_empty(), "{failures:?}");
                assert_eq!(both.compared > alone.compared, judged, "{reader} of {formula}");
            }
        }
    }
}

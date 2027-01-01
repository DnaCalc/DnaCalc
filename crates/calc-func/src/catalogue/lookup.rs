//! The lookup and reference family fragment: INDEX, MATCH, XMATCH, XLOOKUP, VLOOKUP, HLOOKUP,
//! LOOKUP, CHOOSE, ROW, COLUMN, ROWS, COLUMNS and AREAS, and their kernels.
//!
//! A lookup searches one row or one column of cells: part of a reference's single area, read
//! through the services' cell reader, which visits the cells that hold a value (a cell it does not
//! visit is blank), or part of an array argument. Every read stays inside the reference the call
//! is given, except LOOKUP's answer from a result reference shorter than the position found,
//! which Excel reads past its end (the engine files each cell read as an input of the formula),
//! and the work and memory of a search follow the cells the reader visits, not the area's size,
//! so a whole column costs what it holds.
//!
//! Matching sees a value as one of five kinds: a number, text, a logical, an error or blank. Two
//! values match only when they are of one kind and equal: numbers by their exact binary64 value
//! (no near-equality), logicals by value, and text as calc_func's comparison operators equate it,
//! ignoring case, refused where that comparison cannot decide. Text that reads as a number is
//! text: "2" never matches 2. A text lookup value longer than 255 UTF-16 code units is #VALUE! for
//! MATCH, VLOOKUP, HLOOKUP and LOOKUP.
//!
//! MATCH with match_type 0, VLOOKUP and HLOOKUP in exact mode and XMATCH and XLOOKUP with
//! match_mode 2 read a text lookup value that holds `*`, `?` or `~` as a wildcard pattern
//! ([`wildcard`]); a pattern matches text cells only. A text lookup value that holds none is
//! there a pattern of one literal run, which matches a text cell of its own length in UTF-16 code
//! units that the comparison holds equal: ss does not match U+00DF, nor does a text match itself
//! with a soft hyphen added, while XMATCH and XLOOKUP in exact mode, and the approximate searches,
//! take such texts as equal. MATCH, VLOOKUP and HLOOKUP match no text cell longer than 255 code
//! units there. The MATCH family
//! (MATCH, VLOOKUP, HLOOKUP, LOOKUP) reads a blank or omitted lookup value as the number 0; XMATCH
//! and XLOOKUP read it as blank, which matches blank cells.
//! In regex mode (match_mode 3), XMATCH and XLOOKUP use case-sensitive text matching against
//! the shared regex matcher. The search reads blanks as empty text and skips error cells.
//!
//! The approximate searches follow the results Excel gives on unsorted data, not only on sorted
//! data:
//! - MATCH with match_type 1, VLOOKUP and HLOOKUP in approximate mode and LOOKUP bisect the line,
//!   seeing only the cells of the lookup value's kind: at each midpoint the first such cell at or
//!   after it decides (when there is none before the end of the range, the range ends before the
//!   midpoint); an equal cell ends the search at the last of the equal cells that follow it
//!   without a gap, a smaller one moves the range after it, a larger one before it, and the
//!   result is the last smaller cell met.
//! - MATCH with match_type -1 walks the line from the start over the cells of the lookup value's
//!   kind: an equal cell is the result, a larger cell is remembered, and the walk stops at the
//!   first smaller cell; the result is the last larger cell remembered.
//! - XMATCH and XLOOKUP order every value: numbers, then text, then logicals, then errors (#NULL!,
//!   #DIV/0!, #VALUE!, #REF!, #NAME?, #NUM!, #N/A, #GETTING_DATA, #SPILL!, #FIELD!, #CALC!), then
//!   blank cells. Their linear modes take an equal cell when there is one, else the nearest
//!   smaller or larger value, the first of equal candidates in the search's direction: the kind
//!   nearest the lookup value decides first, and candidates are ordered within a kind only when
//!   that kind holds the result; their binary modes bisect over every cell in that order, an equal
//!   cell moving the range toward the start (ascending) or the end (descending) to find the first
//!   or last equal cell. -0 is ordered as +0, as matching compares it.
//!
//! An order a result needs between texts that calc_func's comparison cannot decide, or between
//! #BUSY!, #BLOCKED! or #CONNECT! and another error, an unsupported regex pattern, an array
//! lookup value or multi-element match_type given to the entry directly (the evaluator lifts the call over
//! it) are refused as not modelled. ROW and COLUMN of several rows or columns give the array of
//! their numbers.
//!
//! INDEX returns a reference when its first argument is one, and XLOOKUP and CHOOSE return what
//! they select as it is, so a reference result stays a reference until the consuming context
//! dereferences it. VLOOKUP, HLOOKUP and LOOKUP return the cell's value: a blank cell is Empty.

mod index;
pub use index::{ExactKey, Indexed, LineIndex};

use super::comparison::{self, Want};
use super::information::error_type_number;
use super::kit;
use super::wildcard;
use crate::call::{CellReader, EvalServices, FunctionFault, LazyArguments, Unreadable};
use crate::coerce;
use crate::kernel::{Exit, Site, Step};
use crate::ported::text_kernels::date_integer_floor;
use crate::ported::text_more::{PatternError, RegexPattern, parse_regex_pattern};
use crate::value::{
    ArrayShape, CalcArray, CalcValue, CellKey, CoreRef, GridArea, ReferenceLike, WorksheetErrorCode,
};
use std::cmp::Ordering;
use std::ops::ControlFlow;

use calc_catalogue::lookup::{
    AREAS, CHOOSE, CODE, COLUMN, COLUMNS, ENTRIES as DECLARATIONS, HLOOKUP, INDEX, LOOKUP, MATCH,
    ROW, ROWS, VLOOKUP, XLOOKUP, XMATCH,
};

attach_family! {
    code: CODE; declarations: DECLARATIONS;
    INDEX => Eager(index);
    MATCH => Eager(match_);
    XMATCH => Eager(xmatch);
    XLOOKUP => Eager(xlookup);
    VLOOKUP => Eager(vlookup);
    HLOOKUP => Eager(hlookup);
    LOOKUP => Eager(lookup);
    CHOOSE => Lazy(choose);
    ROW => Eager(row);
    COLUMN => Eager(column);
    ROWS => Eager(rows);
    COLUMNS => Eager(columns);
    AREAS => Eager(areas);
}

// ---------------------------------------------------------------------------------------------
// Values as matching sees them.

/// A lookup value or a held value, as matching sees it.
#[derive(Clone, Copy, Debug)]
enum Item<'a> {
    Number(f64),
    Overflow(f64),
    Text(&'a [u16]),
    Logical(bool),
    Error(WorksheetErrorCode),
    Blank,
    /// A function value, by its name ([`callable_name`]). No cell holds one; in XMATCH's order its
    /// kind follows text and precedes the logicals.
    Callable(&'a str),
}

/// The name a function value is matched and ordered by: a worksheet function's own name, and
/// LAMBDA for every LAMBDA, which is what Excel compares (Excel 16.0.20625, 2026-12-16:
/// `=XMATCH(LAMBDA(x,x),LAMBDA(x,x+1))` and `=XMATCH(LAMBDA(x,x),LAMBDA(y,y))` are 1, so are
/// LAMBDAs over different LET values, `=XMATCH(SUM,HSTACK(MAX,SUM))` is 2,
/// `=XMATCH(SUM,LAMBDA(x,x))` and `=XMATCH(LAMBDA(x,SUM(x)),SUM)` #N/A). The evaluator names
/// each value so ([`calc_value::CallableValue::summary`]).
pub(super) fn callable_name(value: &CalcValue) -> Option<&str> {
    value.callable_value().map(|callable| callable.summary())
}

/// The order of two function values: the worksheet functions by name, character by character,
/// then every LAMBDA (Excel 16.0.20625, 2026-12-16: SORTBY places COUNT before ISNA and SUM, ABS
/// before PI and XLOOKUP, XLOOKUP before ZTEST, T.TEST before TTEST, NORM.DIST before NORMDIST,
/// LEN before LENB, SUM before SUMIF, and ZTEST, ABS and XLOOKUP before a LAMBDA; XMATCH's and
/// MATCH's approximate and binary searches agree).
pub(super) fn callable_order(a: &str, b: &str) -> Ordering {
    let lambda = calc_catalogue::binding_spelling(calc_catalogue::BindingForm::Lambda);
    (a == lambda).cmp(&(b == lambda)).then_with(|| a.cmp(b))
}

impl Item<'_> {
    /// The kind's place in XMATCH's order: numbers, text, LAMBDAs, logicals, errors, blank cells.
    fn rank(self) -> u8 {
        match self {
            Item::Number(_) | Item::Overflow(_) => 0,
            Item::Text(_) => 1,
            Item::Callable(_) => 2,
            Item::Logical(_) => 3,
            Item::Error(_) => 4,
            Item::Blank => 5,
        }
    }
}

/// A held value as an item. A blank cell is Blank; an array or a reference held in a cell or an
/// array, and a number that is not a worksheet number, are refused naming argument `index`. An
/// element not read yet ([`CalcValue::unread`]) ends the call asking for its cell: every search
/// takes its values here, so it reads only the elements it probes (dc-n15y2, Excel 16.0.20625,
/// batch c12 of 2026-12-18: in E86, `=MATCH(3,B86:E86*1,-1)+B86` over 20, 3 and a blank is 22,
/// the walk ending at the 3 before E86, and so is `=XMATCH(3,B78:E78*1,0,-2)+B78` in E78).
fn item<'v>(site: &Site<'_>, index: usize, value: &'v CalcValue) -> Step<Item<'v>> {
    if let Some(cell) = value.unread_cell() {
        return Err(Exit::Fault(FunctionFault::UnreadElement { cell }));
    }
    if let Some(name) = callable_name(value) {
        return Ok(Item::Callable(name));
    }
    Ok(match value.core_ref() {
        CoreRef::Number(n) if value.is_excel_overflow() => Item::Overflow(n),
        CoreRef::Number(n) => Item::Number(site.argument(index, coerce::operand(n))?),
        CoreRef::Text(text) => Item::Text(text.utf16_code_units()),
        CoreRef::Logical(b) => Item::Logical(b),
        CoreRef::Error(code) => Item::Error(code),
        CoreRef::Empty | CoreRef::Missing => Item::Blank,
        // A reference an array of references holds is searched as the #VALUE! it shows, while the
        // result keeps it (calc_catalogue::HeldReferences::Kept; Excel 16.0.20625, sweep280 whole
        // r6 ref4, 1 and 10 in K1:K2: `=VLOOKUP(10,HSTACK(OFFSET(K1,{0;1},0),{5;6}),2,FALSE)` and
        // `..,TRUE)` are #N/A, `=HLOOKUP(10,VSTACK(OFFSET(K1,{0,1},0),{5,6}),2,FALSE)` and
        // `=LOOKUP(10,OFFSET(K1,{0;1},0),{5;6})` #N/A, `=VLOOKUP(2,HSTACK({1;2},OFFSET(K1,{0;1},0)),2,TRUE)` 10).
        CoreRef::Reference(_) => Item::Error(WorksheetErrorCode::Value),
        CoreRef::Array(_) => return Err(site.not_modelled(Some(index))),
    })
}

/// How a function family reads a blank or omitted lookup value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlankKey {
    /// The MATCH family: as the number 0.
    Zero,
    /// XMATCH and XLOOKUP: as blank.
    Blank,
}

/// The lookup value, argument 0: its error is the result, an array is refused (Excel lifts the
/// function over it), a blank or omitted value reads as `blank` says, and a LAMBDA matches only
/// a function value (Excel 16.0.20625, 2026-12-16: `=MATCH(LAMBDA(x,x),B1:B5,0)` is #N/A in
/// every match_type, `=MATCH(LAMBDA(x,x),B1:B5,"abc")` #VALUE!).
fn lookup_key<'v>(site: &Site<'_>, value: &'v CalcValue, blank: BlankKey) -> Step<Item<'v>> {
    if value.callable_value().is_some() {
        return item(site, 0, value);
    }
    match value.core_ref() {
        CoreRef::Error(code) => Err(Exit::Error(code)),
        CoreRef::Empty | CoreRef::Missing if blank == BlankKey::Zero => Ok(Item::Number(0.0)),
        _ => item(site, 0, value),
    }
}

/// The MATCH family's limit: a text lookup value of more than 255 UTF-16 code units is #VALUE!.
fn text_limit(key: Item<'_>) -> Step<()> {
    match key {
        Item::Text(units) if units.len() > 255 => Err(Exit::Error(WorksheetErrorCode::Value)),
        _ => Ok(()),
    }
}

/// Whether two items of one kind are equal: numbers by exact value, text through calc_func's
/// comparison (refused where it cannot decide), and two blanks always.
fn equal(site: &Site<'_>, a: Item<'_>, b: Item<'_>) -> Step<bool> {
    match (a, b) {
        (Item::Number(x), Item::Number(y)) => Ok(x == y),
        (Item::Overflow(x), Item::Overflow(y)) => Ok(x.to_bits() == y.to_bits()),
        (Item::Overflow(_), Item::Number(_)) | (Item::Number(_), Item::Overflow(_)) => Ok(false),
        (Item::Text(x), Item::Text(y)) => comparison::texts(x, y, Want::Equality)
            .map(Ordering::is_eq)
            .map_err(|_| site.not_modelled(None)),
        (Item::Logical(x), Item::Logical(y)) => Ok(x == y),
        (Item::Error(x), Item::Error(y)) => Ok(x == y),
        (Item::Blank, Item::Blank) => Ok(true),
        (Item::Callable(x), Item::Callable(y)) => Ok(x == y),
        _ => Ok(false),
    }
}

/// XMATCH's order of two items: by kind, then within the kind. Text is ordered through
/// calc_func's comparison and refused where it cannot decide; two errors by their ERROR.TYPE
/// numbers ([`error_type_number`]).
fn order(site: &Site<'_>, a: Item<'_>, b: Item<'_>) -> Step<Ordering> {
    // total_cmp places -0 below +0, which `equal` holds equal: -0 is ordered as +0.
    let unsigned_zero = |n: f64| if n == 0.0 { 0.0 } else { n };
    match (a, b) {
        (Item::Number(x), Item::Number(y))
        | (Item::Overflow(x), Item::Overflow(y))
        | (Item::Overflow(x), Item::Number(y))
        | (Item::Number(x), Item::Overflow(y)) => Ok(unsigned_zero(x).total_cmp(&unsigned_zero(y))),
        (Item::Text(x), Item::Text(y)) => {
            comparison::texts(x, y, Want::Order).map_err(|_| site.not_modelled(None))
        }
        (Item::Logical(x), Item::Logical(y)) => Ok(x.cmp(&y)),
        (Item::Error(x), Item::Error(y)) => Ok(error_type_number(x).cmp(&error_type_number(y))),
        (Item::Blank, Item::Blank) => Ok(Ordering::Equal),
        (Item::Callable(x), Item::Callable(y)) => Ok(callable_order(x, y)),
        (a, b) => Ok(a.rank().cmp(&b.rank())),
    }
}

/// What an exact search compares each cell with: the lookup value, or the pattern it holds.
enum Target<'k> {
    Value(Item<'k>),
    /// A text lookup value in a search that reads wildcards ([`wildcard`]); one holding none is
    /// a pattern of one literal run, so it matches equal text of its own length. The MATCH
    /// family's pattern matches no text cell longer than the bound.
    Pattern(wildcard::Pattern, Option<usize>),
    Regex(RegexPattern),
}

fn regex_text(site: &Site<'_>, index: usize, item: Item<'_>) -> Step<String> {
    let value = match item {
        Item::Text(units) => {
            return String::from_utf16(units).map_err(|_| site.not_modelled(Some(index)));
        }
        Item::Number(number) => CalcValue::number(number),
        // A number past Excel's largest is matched as its text, "2E+308" (Excel 16.0.20625,
        // sweep280 over-lookup: `=XMATCH("^2E\+308$",E1:E3,3)` is 1, `"-"` #N/A also for its
        // negative).
        Item::Overflow(number) => CalcValue::excel_overflow_number(number).expect("a NaN"),
        Item::Logical(value) => CalcValue::logical(value),
        Item::Blank => return Ok(String::new()),
        Item::Callable(_) => return Err(site.not_modelled(Some(index))),
        Item::Error(code) => return Err(Exit::Error(code)),
    };
    let units = site.text(index, &value)?;
    String::from_utf16(&units).map_err(|_| site.not_modelled(Some(index)))
}

fn regex_error(site: &Site<'_>, error: PatternError) -> Exit {
    match error {
        PatternError::Invalid | PatternError::TooLong => Exit::Error(WorksheetErrorCode::Value),
        PatternError::Unsupported => site.not_modelled(Some(0)),
    }
}

impl<'k> Target<'k> {
    /// The target of an exact search for `key`; `wildcards` reads a text key as a pattern, or
    /// asks for text of its length when it holds none.
    fn new(key: Item<'k>, wildcards: bool) -> Self {
        match key {
            Item::Text(units) if wildcards => Target::Pattern(wildcard::Pattern::wildcards(units), None),
            _ => Target::Value(key),
        }
    }

    /// The target of MATCH's, VLOOKUP's and HLOOKUP's exact search, which reads wildcards and
    /// matches no text cell longer than 255 UTF-16 code units (Excel 16.0, 2026-12-16, sweep280
    /// text/matchlong.txt: MATCH of a* and of * against 256 a's, VLOOKUP and HLOOKUP of a* are
    /// #N/A, while 255 a's match, and XMATCH, XLOOKUP, COUNTIF and SEARCH match the longer text).
    fn match_family(key: Item<'k>) -> Self {
        match Self::new(key, true) {
            Target::Pattern(pattern, _) => Target::Pattern(pattern, Some(255)),
            other => other,
        }
    }

    fn regex(site: &Site<'_>, key: Item<'_>) -> Step<Self> {
        parse_regex_pattern(&regex_text(site, 0, key)?, true)
            .map(Target::Regex)
            .map_err(|error| regex_error(site, error))
    }

    fn hits(&self, site: &Site<'_>, cell: Item<'_>) -> Step<bool> {
        match (self, cell) {
            (Target::Value(key), cell) => equal(site, *key, cell),
            (Target::Pattern(_, Some(longest)), Item::Text(text)) if text.len() > *longest => Ok(false),
            (Target::Pattern(pattern, _), Item::Text(text)) => {
                pattern.matches(text).map_err(|_| site.not_modelled(None))
            }
            (Target::Pattern(..), _) => Ok(false),
            // A function value is no text to search (Excel 16.0.20625, 2026-12-16:
            // `=XMATCH(".*",LAMBDA(x,x),3)` is #N/A, `=XMATCH(".*",HSTACK(SUM,"a"),3)` 2).
            (Target::Regex(_), Item::Error(_) | Item::Callable(_)) => Ok(false),
            (Target::Regex(pattern), cell) => pattern
                .matches(&regex_text(site, 1, cell)?, Some(1))
                .map(|matched| !matched.found.is_empty())
                .map_err(|error| regex_error(site, error)),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Lines: the row or column a lookup searches.

/// One row or one column of cells: part of a reference argument's area, or of an array argument,
/// or a single value.
#[derive(Clone, Copy)]
enum Line<'a> {
    /// A one-row or one-column area of the reference at argument `index`, read through the cell
    /// reader.
    Area { area: GridArea, index: usize },
    /// Row `fixed` (`along_row`) or column `fixed` of an array.
    Array {
        array: &'a CalcArray,
        along_row: bool,
        fixed: usize,
    },
    /// A single value, a line of one cell.
    One(&'a CalcValue),
}

impl Line<'_> {
    fn len(&self) -> u64 {
        match *self {
            Line::Area { area, .. } => area.cell_count(),
            Line::Array {
                array, along_row, ..
            } => {
                let shape = array.shape();
                (if along_row { shape.cols } else { shape.rows }) as u64
            }
            Line::One(_) => 1,
        }
    }

    /// Calls `visit` with each held (not blank) cell of the line, in order, with its position,
    /// until `visit` breaks. A reader that refuses the area, visits a cell outside it or visits
    /// cells out of order cannot supply the line: ReferenceUnreadable.
    fn scan(
        &self,
        site: &Site<'_>,
        services: &mut EvalServices<'_>,
        visit: &mut dyn FnMut(u64, &CalcValue) -> Step<ControlFlow<()>>,
    ) -> Step<()> {
        match *self {
            Line::Area { area, index } => {
                let first = area.first();
                let along_row = area.row_count() == 1;
                let cells = reader(site, services, index)?;
                let unreadable = || {
                    Exit::Fault(FunctionFault::ReferenceUnreadable {
                        id: site.id(),
                        index,
                    })
                };
                let mut stopped = Ok(());
                let mut next = 0u64;
                let read = cells.read_area(area, &mut |key: CellKey, value: &CalcValue| {
                    let step = if !area.contains(key) {
                        Err(unreadable())
                    } else {
                        let at = if along_row {
                            u64::from(key.column() - first.column())
                        } else {
                            u64::from(key.row() - first.row())
                        };
                        if at < next {
                            Err(unreadable())
                        } else {
                            next = at + 1;
                            if matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
                                Ok(ControlFlow::Continue(()))
                            } else {
                                visit(at, value)
                            }
                        }
                    };
                    match step {
                        Ok(flow) => flow,
                        Err(exit) => {
                            stopped = Err(exit);
                            ControlFlow::Break(())
                        }
                    }
                });
                read.map_err(|Unreadable| unreadable())?;
                stopped
            }
            Line::Array {
                array,
                along_row,
                fixed,
            } => {
                for at in 0..self.len() as usize {
                    let (row, column) = if along_row { (fixed, at) } else { (at, fixed) };
                    let value = array.get(row, column).expect("a cell of the array");
                    if matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
                        continue;
                    }
                    if visit(at as u64, value)?.is_break() {
                        break;
                    }
                }
                Ok(())
            }
            Line::One(value) => {
                if !matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
                    // The only cell: whether the visit breaks changes nothing.
                    let _ = visit(0, value)?;
                }
                Ok(())
            }
        }
    }

    /// The cell at position `at`, which is below the line's length: its value, or None when it
    /// is blank. An area reads that cell alone (the reader's one-cell read).
    fn at(
        &self,
        site: &Site<'_>,
        services: &mut EvalServices<'_>,
        at: u64,
    ) -> Step<Option<CalcValue>> {
        let mut found = None;
        let one = match *self {
            Line::Area { area, index } => {
                let first = area.first();
                let cell = if area.row_count() == 1 {
                    (first.row(), first.column() + at as u32)
                } else {
                    (first.row() + at as u32, first.column())
                };
                Line::Area {
                    area: span(area, cell, cell),
                    index,
                }
            }
            Line::Array {
                array,
                along_row,
                fixed,
            } => {
                let (row, column) = if along_row {
                    (fixed, at as usize)
                } else {
                    (at as usize, fixed)
                };
                Line::One(array.get(row, column).expect("a cell of the array"))
            }
            Line::One(value) => Line::One(value),
        };
        one.scan(site, services, &mut |_, value| {
            found = Some(value.clone());
            Ok(ControlFlow::Break(()))
        })?;
        Ok(found)
    }

    /// The held cells of the line, in order.
    fn held(&self, site: &Site<'_>, services: &mut EvalServices<'_>) -> Step<Held> {
        let mut cells = Vec::new();
        self.scan(site, services, &mut |at, value| {
            cells.push((at, value.clone()));
            Ok(ControlFlow::Continue(()))
        })?;
        Ok(Held {
            len: self.len(),
            cells,
        })
    }
}

/// The held cells of a line by position, in increasing order; every other position is blank.
struct Held {
    len: u64,
    cells: Vec<(u64, CalcValue)>,
}

impl Held {
    /// The first (`from_end` false) or last blank position, if any.
    fn blank(&self, from_end: bool) -> Option<u64> {
        if from_end {
            let mut expected = self.len;
            for (at, _) in self.cells.iter().rev() {
                if at + 1 != expected {
                    return Some(expected - 1);
                }
                expected = *at;
            }
            expected.checked_sub(1)
        } else {
            let mut expected = 0;
            for (at, _) in &self.cells {
                if *at != expected {
                    return Some(expected);
                }
                expected = at + 1;
            }
            (expected < self.len).then_some(expected)
        }
    }
}

/// The services' cell reader, which a kernel needs to read the reference at argument `index`.
fn reader<'a, 's>(
    site: &Site<'_>,
    services: &'a mut EvalServices<'s>,
    index: usize,
) -> Step<&'a mut (dyn CellReader + 's)> {
    services
        .cells()
        .ok_or(Exit::Fault(FunctionFault::ReferenceUnreadable {
            id: site.id(),
            index,
        }))
}

/// The value of one cell of the reference at argument `index`: the held value, or Empty for a
/// blank cell.
fn cell_value(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    index: usize,
    key: CellKey,
) -> Step<CalcValue> {
    let mut found = CalcValue::empty();
    Line::Area {
        area: GridArea::cell(key),
        index,
    }
    .scan(site, services, &mut |_, value| {
        found = value.clone();
        Ok(ControlFlow::Break(()))
    })?;
    Ok(found)
}

/// A rectangle of cells a lookup reads lines from: a reference's single area, an array, or a
/// single value.
#[derive(Clone, Copy)]
enum Grid<'a> {
    Area { area: GridArea, index: usize },
    Array(&'a CalcArray),
    One(&'a CalcValue),
}

impl<'a> Grid<'a> {
    fn rows(&self) -> u64 {
        match self {
            Grid::Area { area, .. } => u64::from(area.row_count()),
            Grid::Array(array) => array.shape().rows as u64,
            Grid::One(_) => 1,
        }
    }

    fn columns(&self) -> u64 {
        match self {
            Grid::Area { area, .. } => u64::from(area.column_count()),
            Grid::Array(array) => array.shape().cols as u64,
            Grid::One(_) => 1,
        }
    }

    /// Row `row` (0-based) as a line.
    fn row_line(&self, row: u64) -> Line<'a> {
        match *self {
            Grid::Area { area, index } => {
                let first = area.first();
                let row = first.row() + row as u32;
                Line::Area {
                    area: span(area, (row, first.column()), (row, area.last().column())),
                    index,
                }
            }
            Grid::Array(array) => Line::Array {
                array,
                along_row: true,
                fixed: row as usize,
            },
            Grid::One(value) => Line::One(value),
        }
    }

    /// Column `column` (0-based) as a line.
    fn column_line(&self, column: u64) -> Line<'a> {
        match *self {
            Grid::Area { area, index } => {
                let first = area.first();
                let column = first.column() + column as u32;
                Line::Area {
                    area: span(area, (first.row(), column), (area.last().row(), column)),
                    index,
                }
            }
            Grid::Array(array) => Line::Array {
                array,
                along_row: false,
                fixed: column as usize,
            },
            Grid::One(value) => Line::One(value),
        }
    }

    /// The grid as one line, when it has one row or one column.
    fn line(&self) -> Option<Line<'a>> {
        if self.rows() == 1 {
            Some(self.row_line(0))
        } else if self.columns() == 1 {
            Some(self.column_line(0))
        } else {
            None
        }
    }

    /// The value of the cell at `row` and `column` (0-based): read through the cell reader for a
    /// reference, Empty for a blank cell.
    fn value(
        &self,
        site: &Site<'_>,
        services: &mut EvalServices<'_>,
        row: u64,
        column: u64,
    ) -> Step<CalcValue> {
        match *self {
            Grid::Area { area, index } => {
                let first = area.first();
                let key = CellKey::new(
                    area.sheet(),
                    first.row() + row as u32,
                    first.column() + column as u32,
                )
                .expect("a cell of the area");
                cell_value(site, services, index, key)
            }
            Grid::Array(array) => {
                let value = array
                    .get(row as usize, column as usize)
                    .expect("a cell of the array");
                Ok(match value.core_ref() {
                    CoreRef::Missing => CalcValue::empty(),
                    _ => value.clone(),
                })
            }
            Grid::One(value) => Ok(value.clone()),
        }
    }
}

/// The area of `area`'s sheet from `(row, column)` to `(row, column)`, both inside `area`.
fn span(area: GridArea, first: (u32, u32), last: (u32, u32)) -> GridArea {
    let key = |(row, column)| CellKey::new(area.sheet(), row, column).expect("a cell of the area");
    GridArea::new(key(first), key(last)).expect("corners of one sheet")
}

/// What a lookup argument at `index` is as a grid, or why it is none.
enum Shape<'a> {
    Grid(Grid<'a>),
    /// An error value: the call's result.
    Error(WorksheetErrorCode),
    /// A reference of several areas.
    Areas,
    /// Blank or omitted.
    Blank,
}

fn shape(value: &CalcValue, index: usize) -> Shape<'_> {
    if value.callable_value().is_some() {
        return Shape::Grid(Grid::One(value));
    }
    match value.core_ref() {
        CoreRef::Reference(reference) => match reference.areas() {
            [area] => Shape::Grid(Grid::Area { area: *area, index }),
            _ => Shape::Areas,
        },
        CoreRef::Array(array) => Shape::Grid(Grid::Array(array)),
        CoreRef::Error(code) => Shape::Error(code),
        CoreRef::Empty | CoreRef::Missing => Shape::Blank,
        CoreRef::Number(_) | CoreRef::Text(_) | CoreRef::Logical(_) => {
            Shape::Grid(Grid::One(value))
        }
    }
}

/// MATCH, VLOOKUP and HLOOKUP read a lookup array or table given as a single value, which they
/// do not search, as a number when it is text of at most 255 UTF-16 code units: #VALUE! when it
/// does not read as one (Excel 16.0.20625, 2026-12-16: `=MATCH(5,"5",0)`, `"5%"` and `"R5"` in
/// en-ZA are #N/A, `"a"`, `""`, `"TRUE"` and `"1/1/2000"` #VALUE! whatever the lookup value,
/// before the other arguments' errors; `=MATCH(5,REPT("a",256),0)` is #N/A; `=VLOOKUP(3,"a",1)`
/// and `=HLOOKUP(3,"",1)` are #VALUE!, `=VLOOKUP(3,"5",1)` #N/A).
fn read_single_text(site: &Site<'_>, value: &CalcValue) -> Step<()> {
    if let CoreRef::Text(text) = value.core_ref()
        && text.utf16_code_units().len() <= 255
    {
        site.number_argument(1, value)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Searches.

/// Where an exact search of `line` ends, from the index earlier searches of the same cells left
/// with the reader ([`CellReader::search_line`]); `None` when the line is to be searched.
fn from_index(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    target: &Target<'_>,
    from_end: bool,
) -> Option<Option<u64>> {
    let Line::Area { area, .. } = line else {
        return None;
    };
    let key = ExactKey::new(site, target, from_end)?;
    services.cells()?.search_line(area, &key)
}

/// The position of the first cell of `line` that `target` hits, in a walk from the start; the
/// walk stops there.
fn first_hit(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    target: &Target<'_>,
) -> Step<Option<u64>> {
    if let Some(found) = from_index(site, services, line, target, false) {
        return Ok(found);
    }
    let mut found = None;
    line.scan(site, services, &mut |at, value| {
        if target.hits(site, item(site, 1, value)?)? {
            found = Some(at);
            return Ok(ControlFlow::Break(()));
        }
        Ok(ControlFlow::Continue(()))
    })?;
    Ok(found)
}

/// The first text cell of `line` that is `units`, or meets it as a pattern (`wildcards`), capitals and small
/// letters apart: the lookups' search for a text on a sheet with the Lotus evaluation option (Excel
/// 16.0.20625.20232, 2026-12-24, over "b.x", "*" and a blank: `=MATCH("B.X",A4:A6,0)` and
/// `=MATCH("B*",A4:A6,0)` are #N/A there and 1 elsewhere, `=MATCH("b*",A4:A6,0)` is 1 in both).
fn lotus_exact(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    units: &[u16],
    wildcards: bool,
) -> Step<Option<u64>> {
    let mut found = None;
    line.scan(site, services, &mut |at, value| {
        let hit = match item(site, 1, value)? {
            Item::Text(held) if wildcards => held.len() <= 255 && wildcard::matches_units(units, held),
            Item::Text(held) => held == units,
            _ => false,
        };
        if hit {
            found = Some(at);
            return Ok(ControlFlow::Break(()));
        }
        Ok(ControlFlow::Continue(()))
    })?;
    Ok(found)
}

/// The approximate search of LOOKUP, and of VLOOKUP and HLOOKUP for a number, on a sheet with the Lotus
/// evaluation option: the cells of the key's kind in turn, the first equal one, else the last before the first
/// larger one. Excel 16.0.20625.20232, 2026-12-24, over "b.x", "*" and a blank: `LOOKUP("b.x",..)` and
/// `LOOKUP("B.X",..)` are row 1, "c" row 2, "a" and "*" #N/A, where the bisection gives row 2 for all; over 1, 2, 2,
/// 3 the three find 2 in the first 2's place (elsewhere the last's) and 2.5 in the last's. MATCH bisects as ever.
fn lotus_walk(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    key: Item<'_>,
) -> Step<Option<u64>> {
    let mut found = None;
    line.scan(site, services, &mut |at, value| {
        let held = item(site, 1, value)?;
        if held.rank() != key.rank() {
            return Ok(ControlFlow::Continue(()));
        }
        Ok(match order(site, held, key)? {
            Ordering::Greater => ControlFlow::Break(()),
            Ordering::Equal => {
                found = Some(at);
                ControlFlow::Break(())
            }
            Ordering::Less => {
                found = Some(at);
                ControlFlow::Continue(())
            }
        })
    })?;
    Ok(found)
}

/// Whether a sorted search passes over a cell as it does over one of another kind: a text of more
/// than 255 UTF-16 code units (Excel 16.0.20625, sweep280 longtext.txt: `=LOOKUP("b",VSTACK(
/// REPT("a",256),"c"))` is #N/A, as are VLOOKUP, HLOOKUP and MATCH with type 1 and -1, where 255
/// a's are found; XMATCH and XLOOKUP find both).
fn too_long(cell: Item<'_>) -> bool {
    matches!(cell, Item::Text(units) if units.len() > 255)
}

/// MATCH's bisection over `line` (match_type 1, and VLOOKUP, HLOOKUP and LOOKUP in approximate
/// mode). Over a worksheet area it reads only the cells the bisection meets ([`bisect_area`]), so a
/// lookup reads about log2 of its range's cells, not all of them: n lookups into an n-row table
/// took time growing with n squared (dc-f4ueu, `cargo xtask bench --growth`, shape lookup). An
/// array is bisected over its held cells ([`bisect`]).
fn bisect_line(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    key: Item<'_>,
) -> Step<Option<u64>> {
    match line {
        Line::Area { area, index } => bisect_area(site, services, area, index, key),
        _ => bisect(site, &line.held(site, services)?, key),
    }
}

/// [`bisect`] over a one-row or one-column area, reading its cells on demand: at each midpoint the
/// first cell of the lookup value's kind at or after it, at most `hi`, decides, as [`bisect`]
/// takes it from the held cells. The midpoint's own cell is read alone (the reader's one-cell
/// read); only when it is not of the kind is the rest of the span scanned for the first that is.
fn bisect_area(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    area: GridArea,
    index: usize,
    key: Item<'_>,
) -> Step<Option<u64>> {
    let along_row = area.row_count() == 1;
    let first = area.first();
    let len = area.cell_count();
    // The sub-line of positions `from` to `to` (0-based, inclusive).
    let part = |from: u64, to: u64| {
        let at = |position: u64| {
            if along_row {
                (first.row(), first.column() + position as u32)
            } else {
                (first.row() + position as u32, first.column())
            }
        };
        Line::Area {
            area: span(area, at(from), at(to)),
            index,
        }
    };
    // The first cell of the key's kind in positions `from` to `to`, with its position.
    let of_kind = |services: &mut EvalServices<'_>, from: u64, to: u64| -> Step<Option<(u64, CalcValue)>> {
        let scan = |line: Line<'_>, offset: u64, services: &mut EvalServices<'_>| {
            let mut found = None;
            line.scan(site, services, &mut |at, value| {
                let cell = item(site, 1, value)?;
                if cell.rank() == key.rank() && !too_long(cell) {
                    found = Some((offset + at, value.clone()));
                    return Ok(ControlFlow::Break(()));
                }
                Ok(ControlFlow::Continue(()))
            })?;
            Ok::<_, Exit>(found)
        };
        match scan(part(from, from), from, services)? {
            None if from < to => scan(part(from + 1, to), from + 1, services),
            found => Ok(found),
        }
    };
    let (mut lo, mut hi) = (0i64, len as i64 - 1);
    let mut best = None;
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let Some((at, value)) = of_kind(services, mid as u64, hi as u64)? else {
            hi = mid - 1;
            continue;
        };
        match order(site, item(site, 1, &value)?, key)? {
            Ordering::Equal => {
                // The last of the equal cells that follow without a gap, within the range.
                let mut last = at;
                while (last as i64) < hi {
                    match of_kind(services, last + 1, last + 1)? {
                        Some((next, value)) if equal(site, item(site, 1, &value)?, key)? => last = next,
                        _ => break,
                    }
                }
                return Ok(Some(last));
            }
            Ordering::Less => {
                best = Some(at);
                lo = at as i64 + 1;
            }
            Ordering::Greater => hi = at as i64 - 1,
        }
    }
    Ok(best)
}

/// MATCH's bisection (match_type 1, and VLOOKUP, HLOOKUP and LOOKUP in approximate mode): see the
/// module documentation. A held cell is looked at only when the bisection meets it, as
/// [`bisect_area`] reads a worksheet area, so an element not read yet that it never meets stays
/// unread ([`item`]).
fn bisect(site: &Site<'_>, held: &Held, key: Item<'_>) -> Step<Option<u64>> {
    // The first held cell of the key's kind at a position from `from` to `to`, with its position.
    let of_kind = |from: i64, to: i64| -> Step<Option<(u64, &CalcValue)>> {
        let start = held.cells.partition_point(|(at, _)| (*at as i64) < from);
        for (at, value) in &held.cells[start..] {
            if *at as i64 > to {
                break;
            }
            let cell = item(site, 1, value)?;
            if cell.rank() == key.rank() && !too_long(cell) {
                return Ok(Some((*at, value)));
            }
        }
        Ok(None)
    };
    let (mut lo, mut hi) = (0i64, held.len as i64 - 1);
    let mut best = None;
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let Some((at, value)) = of_kind(mid, hi)? else {
            hi = mid - 1;
            continue;
        };
        match order(site, item(site, 1, value)?, key)? {
            Ordering::Equal => {
                // The last of the equal cells that follow without a gap, within the range.
                let mut last = at;
                while (last as i64) < hi {
                    match of_kind(last as i64 + 1, last as i64 + 1)? {
                        Some((next, value)) if equal(site, item(site, 1, value)?, key)? => last = next,
                        _ => break,
                    }
                }
                return Ok(Some(last));
            }
            Ordering::Less => {
                best = Some(at);
                lo = at as i64 + 1;
            }
            Ordering::Greater => hi = at as i64 - 1,
        }
    }
    Ok(best)
}

/// MATCH's walk for match_type -1: see the module documentation.
fn walk_descending(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    key: Item<'_>,
) -> Step<Option<u64>> {
    let mut best = None;
    line.scan(site, services, &mut |at, value| {
        let cell = item(site, 1, value)?;
        if cell.rank() != key.rank() || too_long(cell) {
            return Ok(ControlFlow::Continue(()));
        }
        Ok(match order(site, cell, key)? {
            Ordering::Equal => {
                best = Some(at);
                ControlFlow::Break(())
            }
            Ordering::Greater => {
                best = Some(at);
                ControlFlow::Continue(())
            }
            Ordering::Less => ControlFlow::Break(()),
        })
    })?;
    // An equal cell ends the walk as the result; a smaller one ends it with the last larger.
    Ok(best)
}

/// XMATCH's match_mode.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Exact,
    NextSmaller,
    NextLarger,
    Wildcard,
    Regex,
}

/// XMATCH's search_mode.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Search {
    FirstToLast,
    LastToFirst,
    Ascending,
    Descending,
}

/// XMATCH's linear search (search_mode 1 or -1).
fn xmatch_linear(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    key: Item<'_>,
    mode: Mode,
    from_end: bool,
) -> Step<Option<u64>> {
    if !from_end && matches!(mode, Mode::Exact | Mode::Wildcard) && !matches!(key, Item::Blank) {
        // A walk from the start may stop at the first hit.
        return first_hit(
            site,
            services,
            line,
            &Target::new(key, mode == Mode::Wildcard),
        );
    }
    if matches!(mode, Mode::Exact | Mode::Wildcard)
        && let Some(found) =
            from_index(site, services, line, &Target::new(key, mode == Mode::Wildcard), from_end)
    {
        return Ok(found);
    }
    let held = line.held(site, services)?;
    if let Item::Blank = key {
        // A blank lookup value matches only blank cells, the first or last of them; with none,
        // the next smaller value is the largest other value, and nothing is larger.
        if let Some(at) = held.blank(from_end) {
            return Ok(Some(at));
        }
        if mode != Mode::NextSmaller {
            return Ok(None);
        }
    }
    let target = Target::new(key, mode == Mode::Wildcard);
    let in_search_order = || -> Box<dyn Iterator<Item = &(u64, CalcValue)>> {
        if from_end {
            Box::new(held.cells.iter().rev())
        } else {
            Box::new(held.cells.iter())
        }
    };
    // An equal cell is the result, the first met: no order is needed when there is one.
    for (at, value) in in_search_order() {
        if target.hits(site, item(site, 1, value)?)? {
            return Ok(Some(*at));
        }
    }
    if matches!(mode, Mode::Exact | Mode::Wildcard) {
        return Ok(None);
    }
    let wanted = if mode == Mode::NextSmaller {
        Ordering::Less
    } else {
        Ordering::Greater
    };
    // The candidates of the kind nearest the lookup value, in the order met: the kinds decide
    // first, so two candidates are ordered within their kind only when that kind holds the result
    // (an order calc_func's comparison cannot decide between two texts refuses only then).
    let mut nearest_kind: Vec<(u64, Item<'_>)> = Vec::new();
    for (at, value) in in_search_order() {
        let cell = item(site, 1, value)?;
        if order(site, cell, key)? != wanted {
            continue;
        }
        match nearest_kind.first() {
            Some((_, kept)) if kept.rank() == cell.rank() => nearest_kind.push((*at, cell)),
            Some((_, kept)) if cell.rank().cmp(&kept.rank()) != wanted.reverse() => {}
            _ => {
                nearest_kind.clear();
                nearest_kind.push((*at, cell));
            }
        }
    }
    let mut best: Option<(u64, Item<'_>)> = None;
    for (at, cell) in nearest_kind {
        let nearer = match best {
            None => true,
            // A strictly nearer candidate replaces the best, so ties keep the first met.
            Some((_, kept)) => order(site, cell, kept)? == wanted.reverse(),
        };
        if nearer {
            best = Some((at, cell));
        }
    }
    // Blank cells sort after every other value: they are the next larger value when no other
    // value is larger.
    match best {
        Some((at, _)) => Ok(Some(at)),
        None if mode == Mode::NextLarger => Ok(held.blank(from_end)),
        None => Ok(None),
    }
}

/// XMATCH's binary search (search_mode 2 or -2): see the module documentation. It reads only the
/// cells it probes, as [`bisect_area`] does.
fn xmatch_binary(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    key: Item<'_>,
    mode: Mode,
    descending: bool,
) -> Step<Option<u64>> {
    let (mut lo, mut hi) = (0i64, line.len() as i64 - 1);
    let (mut exact, mut candidate) = (None, None);
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let value = line.at(site, services, mid as u64)?;
        let cell = match &value {
            Some(value) => item(site, 1, value)?,
            None => Item::Blank,
        };
        let go_left = if cell.rank() == key.rank() && equal(site, cell, key)? {
            exact = Some(mid as u64);
            !descending
        } else if order(site, cell, key)? == Ordering::Less {
            if mode == Mode::NextSmaller {
                candidate = Some(mid as u64);
            }
            descending
        } else {
            if mode == Mode::NextLarger {
                candidate = Some(mid as u64);
            }
            !descending
        };
        if go_left {
            hi = mid - 1;
        } else {
            lo = mid + 1;
        }
    }
    Ok(exact.or(candidate))
}

/// An index argument at `index` read as a whole number ([`Site::whole_number_argument`]): worksheet
/// number coercion, its error the result, a number past Excel's largest the most negative whole
/// number.
fn index_number(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<f64> {
    site.whole_number_argument(index, value)
}

/// XMATCH's and XLOOKUP's match_mode and search_mode use Excel's tolerant integer floor.
/// An unknown mode or a pattern match with a binary search is #VALUE!.
fn modes(
    site: &Site<'_>,
    match_mode: Option<(usize, &CalcValue)>,
    search_mode: Option<(usize, &CalcValue)>,
) -> Step<(Mode, Search)> {
    let read = |argument: Option<(usize, &CalcValue)>, default: f64| -> Step<f64> {
        match argument {
            None => Ok(default),
            Some((_, value)) if value.is_missing() || value.is_empty() => Ok(0.0),
            Some((index, value)) => index_number(site, index, value).map(date_integer_floor),
        }
    };
    let mode_number = read(match_mode, 0.0)?;
    let search_number = match search_mode {
        Some((_, value)) if value.is_missing() => 1.0,
        _ => read(search_mode, 1.0)?,
    };
    let invalid = || Exit::Error(WorksheetErrorCode::Value);
    let mode = match mode_number {
        0.0 => Mode::Exact,
        -1.0 => Mode::NextSmaller,
        1.0 => Mode::NextLarger,
        2.0 => Mode::Wildcard,
        3.0 => Mode::Regex,
        _ => return Err(invalid()),
    };
    let search = match search_number {
        1.0 => Search::FirstToLast,
        -1.0 => Search::LastToFirst,
        2.0 => Search::Ascending,
        -2.0 => Search::Descending,
        _ => return Err(invalid()),
    };
    if matches!(mode, Mode::Wildcard | Mode::Regex)
        && matches!(search, Search::Ascending | Search::Descending)
    {
        return Err(invalid());
    }
    Ok((mode, search))
}

/// Regex uses the held values and the first blank in the requested order, so
/// a search over a sparse range need not visit each blank cell.
fn regex_search(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    key: Item<'_>,
    from_end: bool,
) -> Step<Option<u64>> {
    // A LAMBDA is no pattern and matches nothing (`=XMATCH(LAMBDA(x,x),{"a",TRUE},3)` is #N/A).
    if matches!(key, Item::Callable(_)) {
        return Ok(None);
    }
    let target = Target::regex(site, key)?;
    let matches_blank = target.hits(site, Item::Blank)?;
    let held = line.held(site, services)?;
    let blank = if matches_blank { held.blank(from_end) } else { None };
    let mut cells = held.cells.iter();
    while let Some((at, value)) = if from_end { cells.next_back() } else { cells.next() } {
        if blank.is_some_and(|blank| if from_end { blank > *at } else { blank < *at }) {
            return Ok(blank);
        }
        if target.hits(site, item(site, 1, value)?)? {
            return Ok(Some(*at));
        }
    }
    Ok(blank)
}

/// XMATCH's search of `line` for `key`.
fn xsearch(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    key: Item<'_>,
    mode: Mode,
    search: Search,
) -> Step<Option<u64>> {
    if mode == Mode::Regex {
        return regex_search(site, services, line, key, search == Search::LastToFirst);
    }
    match search {
        Search::FirstToLast => xmatch_linear(site, services, line, key, mode, false),
        Search::LastToFirst => xmatch_linear(site, services, line, key, mode, true),
        Search::Ascending | Search::Descending => {
            xmatch_binary(site, services, line, key, mode, search == Search::Descending)
        }
    }
}

/// A 1-based position as the number a function returns.
fn position(site: &Site<'_>, at: u64) -> Step<CalcValue> {
    // A position is below 2^34, which binary64 holds exactly.
    site.number((at + 1) as f64)
}

// ---------------------------------------------------------------------------------------------
// MATCH, XMATCH.

/// MATCH(lookup_value, lookup_array, [match_type]): the 1-based position of the lookup value in a
/// row or a column. match_type is read as a number and only its sign counts: 0 an exact match
/// (with wildcards), positive (the default) the bisection, negative the descending walk; an
/// omitted or blank match_type is 0. A reference match_type is read at the cell where it meets the
/// formula's row or column, as implicit intersection reads it; a reference that does not meet it,
/// of several areas, or whose cell holds an error or text that is no number, is #REF!. A lookup
/// array that is not one row or one column, a reference of several areas, and a lookup array that
/// is a single value and not a reference are #N/A, as is no match; a single text value is first
/// read as a number, #VALUE! when it does not read as one (text of more than 255 UTF-16 code units
/// is not read).
fn match_(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(MATCH, services);
    Site::finish(matched(&site, arguments, services))
}

/// The cell of `area` that a formula at `caller` reads by implicit intersection: the area's
/// only cell, else the cell in the caller's row of a one-column area, in its column of a one-row
/// area, or the caller's own cell inside a larger area; `None` when the area does not meet the
/// caller's row or column on its sheet.
pub(super) fn intersected(area: GridArea, caller: CellKey) -> Option<CellKey> {
    let (first, last) = (area.first(), area.last());
    if area.cell_count() == 1 {
        return Some(first);
    }
    if area.sheet() != caller.sheet() {
        return None;
    }
    let pick = |from: u32, to: u32, at: u32| match from == to {
        true => Some(from),
        false => (from..=to).contains(&at).then_some(at),
    };
    let row = pick(first.row(), last.row(), caller.row())?;
    let column = pick(first.column(), last.column(), caller.column())?;
    CellKey::new(area.sheet(), row, column).ok()
}

fn matched(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    // CalcFml lifts a multi-cell mode, an array taken out of a group's cell included (calc-value
    // `CalcArray::over_box`). A single array element reaches this entry as a value, with no
    // reference coercion (dc-onj5b).
    let mode = match arguments.get(2) {
        Some(value) => match value.core_ref() {
            CoreRef::Array(array) if array.cell_count() == 1 => array.get(0, 0),
            CoreRef::Array(_) => return Err(site.not_modelled(Some(2))),
            _ => Some(value),
        },
        None => None,
    };
    // The lookup value's error, then its length, come before the other arguments' errors (Excel
    // 16.0.20625, 2026-12-16: `=MATCH(REPT("a",256),#N/A,C1)` and
    // `=MATCH(REPT("a",256),A1:C1,#N/A)` are #VALUE!, `=MATCH(#N/A,#DIV/0!,#NULL!)` #N/A).
    let key = lookup_key(site, &arguments[0], BlankKey::Zero)?;
    text_limit(key)?;
    let grid = match shape(&arguments[1], 1) {
        Shape::Error(code) => return Err(Exit::Error(code)),
        Shape::Grid(Grid::One(value)) => {
            read_single_text(site, value)?;
            None
        }
        Shape::Grid(grid) => Some(grid),
        Shape::Areas | Shape::Blank => None,
    };
    let sign = match mode {
        None => 1.0,
        Some(value) if value.is_missing() || value.is_empty() => 0.0,
        Some(value) => match value.core_ref() {
            // Excel 16.0.20625 (2026-12-16), formula at AC1: `=MATCH(6,B1:B5,D1:D8)` reads D1,
            // `A:A` A1, `A1:AD1` the formula's own cell, while `D7:D8`, `A1:D1`, `D1:E2` and
            // `(D1:D8,D7)` are #REF!.
            CoreRef::Reference(reference) => {
                let ref_error = Exit::Error(WorksheetErrorCode::Ref);
                let [area] = reference.areas() else {
                    return Err(ref_error);
                };
                // An array formula reads the first cell (Excel 16.0.20729, engine cases ms-rankcut-match and -codes).
                let at = if area.cell_count() == 1 || services.whole_arrays() {
                    area.first()
                } else {
                    let caller = services
                        .host()
                        .and_then(|host| host.caller())
                        .ok_or_else(|| site.not_modelled(Some(2)))?;
                    intersected(*area, caller).ok_or(ref_error)?
                };
                let cell = cell_value(site, services, 2, at)?;
                match cell.core_ref() {
                    CoreRef::Empty => 0.0,
                    CoreRef::Error(_) => return Err(Exit::Error(WorksheetErrorCode::Ref)),
                    _ => kit::value_as_stored(site, 2, &cell).map_err(|exit| match exit {
                        Exit::Error(_) => Exit::Error(WorksheetErrorCode::Ref),
                        fault => fault,
                    })?,
                }
            }
            _ => kit::value_as_stored(site, 2, value)?,
        },
    };
    let not_found = Exit::Error(WorksheetErrorCode::NA);
    let line = match grid {
        // A single value given directly is not searched.
        Some(Grid::One(_)) | None => return Err(not_found),
        Some(grid) => grid.line().ok_or(not_found)?,
    };
    // Only the sign counts: a number past Excel's largest has none and is an exact match (Excel
    // 16.0.20625, sweep280 over-int1: `=MATCH(9,{9;5;1},E1)` is 1 and `=MATCH(0,{1;5;9},E1)`
    // #N/A, E1 holding it or its negative).
    let found = if sign > 0.0 {
        bisect_line(site, services, line, key)?
    } else if sign < 0.0 {
        walk_descending(site, services, line, key)?
    } else {
        match key {
            Item::Text(units) if services.lotus_evaluation() => lotus_exact(site, services, line, units, true)?,
            _ => first_hit(site, services, line, &Target::match_family(key))?,
        }
    };
    match found {
        Some(at) => position(site, at),
        None => Err(Exit::Error(WorksheetErrorCode::NA)),
    }
}

/// XMATCH(lookup_value, lookup_array, [match_mode], [search_mode]): the 1-based position, by the
/// modes the module documentation describes. A lookup array of more than one row and column is
/// #VALUE!, a reference of several areas #N/A; a single value is a line of one cell. A blank or
/// omitted lookup array is #VALUE! in its argument's turn, before the modes are read.
fn xmatch(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(XMATCH, services);
    Site::finish(xmatched(&site, arguments, services))
}

fn xmatched(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    let key = lookup_key(site, &arguments[0], BlankKey::Blank)?;
    let grid = match shape(&arguments[1], 1) {
        Shape::Error(code) => return Err(Exit::Error(code)),
        Shape::Areas => None,
        Shape::Blank => return Err(Exit::Error(WorksheetErrorCode::Value)),
        Shape::Grid(grid) => Some(grid),
    };
    let (mode, search) = modes(
        site,
        arguments.get(2).map(|value| (2, value)),
        arguments.get(3).map(|value| (3, value)),
    )?;
    let Some(grid) = grid else {
        return Err(Exit::Error(WorksheetErrorCode::NA));
    };
    let line = grid.line().ok_or(Exit::Error(WorksheetErrorCode::Value))?;
    match xsearch(site, services, line, key, mode, search)? {
        Some(at) => position(site, at),
        None => Err(Exit::Error(WorksheetErrorCode::NA)),
    }
}

// ---------------------------------------------------------------------------------------------
// XLOOKUP.

/// XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode],
/// [search_mode]): XMATCH's search of lookup_array, and the matching row (a vertical lookup
/// array) or column (a horizontal one) of return_array, which must have as many rows or columns:
/// a reference into return_array when it is one, else the array's part. With no match the result
/// is if_not_found as it is, or #N/A when it is omitted. A lookup array of one cell selects the
/// whole of a return array of one row, else of one column; a return array of more rows and columns
/// is #VALUE! for it. A blank or omitted lookup or return array is #VALUE! in its argument's turn,
/// before the modes are read; the shape rules apply after them.
fn xlookup(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(XLOOKUP, services);
    Site::finish(xlooked_up(&site, arguments, services))
}

fn xlooked_up(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    let key = lookup_key(site, &arguments[0], BlankKey::Blank)?;
    let lookup_grid = match shape(&arguments[1], 1) {
        Shape::Error(code) => return Err(Exit::Error(code)),
        Shape::Areas => None,
        Shape::Blank => return Err(Exit::Error(WorksheetErrorCode::Value)),
        Shape::Grid(grid) => Some(grid),
    };
    let return_grid = match shape(&arguments[2], 2) {
        Shape::Error(code) => return Err(Exit::Error(code)),
        Shape::Areas => None,
        Shape::Blank => return Err(Exit::Error(WorksheetErrorCode::Value)),
        Shape::Grid(grid) => Some(grid),
    };
    let (mode, search) = modes(
        site,
        arguments.get(4).map(|value| (4, value)),
        arguments.get(5).map(|value| (5, value)),
    )?;
    let Some(lookup_grid) = lookup_grid else {
        return Err(Exit::Error(WorksheetErrorCode::NA));
    };
    let value_error = Exit::Error(WorksheetErrorCode::Value);
    let line = lookup_grid
        .line()
        .ok_or(Exit::Error(WorksheetErrorCode::Value))?;
    let Some(return_grid) = return_grid else {
        return Err(Exit::Error(WorksheetErrorCode::NA));
    };
    let (rows, columns) = (lookup_grid.rows(), lookup_grid.columns());
    // Whether the result is a row of the return array (true) or a column.
    let by_row = if rows == 1 && columns == 1 {
        if return_grid.rows() == 1 {
            true
        } else if return_grid.columns() == 1 {
            false
        } else {
            return Err(value_error);
        }
    } else if columns == 1 {
        if return_grid.rows() != rows {
            return Err(value_error);
        }
        true
    } else {
        if return_grid.columns() != columns {
            return Err(value_error);
        }
        false
    };
    let chosen = xsearch(site, services, line, key, mode, search)?;
    observe_lookup(site, services, line, return_grid, key, mode, chosen, by_row)?;
    let Some(at) = chosen else {
        return match arguments.get(3) {
            Some(fallback) if !fallback.is_missing() => Ok(fallback.clone()),
            _ => Err(Exit::Error(WorksheetErrorCode::NA)),
        };
    };
    // A match of one cell is a cell only over a lookup and a return array both written in the
    // formula ([`CalcValue::written_reference`]); over one a function, an operator or a LET name
    // gave, it is an area of one cell.
    let written = arguments[1].is_written() && arguments[2].is_written();
    Ok(part(&arguments[2], return_grid, by_row, at, written))
}

fn observe_lookup(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    line: Line<'_>,
    result: Grid<'_>,
    key: Item<'_>,
    mode: Mode,
    chosen: Option<u64>,
    by_row: bool,
) -> Step<()> {
    use crate::CriterionVerdict::{No, Unknown, Yes};

    let Line::Area { area, .. } = line else {
        return Ok(());
    };
    let result_line = if by_row {
        result.column_line(0)
    } else {
        result.row_line(0)
    };
    let target_area = match result_line {
        Line::Area { area, .. } if result_line.len() == line.len() => Some(area),
        _ => None,
    };
    let Some(observer) = services.conditional_observer() else {
        return Ok(());
    };
    if !observer.begin(site.id(), &[area], target_area) {
        return Err(site.not_modelled(None));
    }
    let held = line.held(site, services)?;
    let observer = services
        .conditional_observer()
        .expect("an admitted diagnostic call");
    let target = if mode == Mode::Regex {
        Target::regex(site, key)?
    } else {
        Target::new(key, mode == Mode::Wildcard)
    };
    let mut cells = held.cells.iter().peekable();
    for offset in 0..held.len {
        let candidate = if cells.peek().is_some_and(|cell| cell.0 == offset) {
            item(site, 1, &cells.next().expect("a held item").1)
        } else {
            Ok(Item::Blank)
        };
        let eligible = candidate.and_then(|candidate| {
            if target.hits(site, candidate)? {
                return Ok(true);
            }
            match mode {
                Mode::NextSmaller => Ok(order(site, candidate, key)? == Ordering::Less),
                Mode::NextLarger => Ok(order(site, candidate, key)? == Ordering::Greater),
                _ => Ok(false),
            }
        });
        let verdict = match eligible {
            Ok(true) => Yes,
            Ok(false) => No,
            Err(_) => Unknown,
        };
        if !observer.observe(offset, &[verdict]) {
            return Err(site.not_modelled(None));
        }
    }
    if let Some(offset) = chosen {
        observer.selected(offset);
    }
    Ok(())
}

/// Row (`by_row`) or column `at` (0-based) of a return grid: a reference into its area (one cell
/// of it a cell where `cell`, else an area), or the array's part, or the single value.
fn part(original: &CalcValue, grid: Grid<'_>, by_row: bool, at: u64, cell: bool) -> CalcValue {
    match grid {
        Grid::Area { area, .. } => {
            let first = area.first();
            let last = area.last();
            let selected = if by_row {
                let row = first.row() + at as u32;
                span(area, (row, first.column()), (row, last.column()))
            } else {
                let column = first.column() + at as u32;
                span(area, (first.row(), column), (last.row(), column))
            };
            // One cell matched over written arrays is a cell, as INDEX's by row and column (Excel
            // 16.0.20625, sweep280 lookup r14 A-kind: `=ROWS(-FORMULATEXT(XLOOKUP(7,E2:E3,E2:E3)))`
            // is 1); over arrays given otherwise an area (sweep280 whole r16 rf2:
            // `=OFFSET(XLOOKUP(1,{1;2;3;4;5;6},A1:A6),COUNT(U),0)` moves as from `A1:A1`).
            CalcValue::reference(if cell {
                ReferenceLike::picked(selected)
            } else {
                ReferenceLike::area(selected)
            })
        }
        Grid::Array(array) => {
            let shape = array.shape();
            let cells: Vec<CalcValue> = if by_row {
                array
                    .row_slice(at as usize)
                    .expect("a row of the array")
                    .to_vec()
            } else {
                (0..shape.rows)
                    .map(|row| {
                        array
                            .get(row, at as usize)
                            .expect("a cell of the array")
                            .clone()
                    })
                    .collect()
            };
            if cells.len() == 1 {
                return cells.into_iter().next().expect("one cell");
            }
            let shape = if by_row {
                ArrayShape {
                    rows: 1,
                    cols: cells.len(),
                }
            } else {
                ArrayShape {
                    rows: cells.len(),
                    cols: 1,
                }
            };
            CalcValue::array(CalcArray::new(shape, cells).expect("a row or column"))
        }
        Grid::One(_) => original.clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// VLOOKUP, HLOOKUP.

/// VLOOKUP(lookup_value, table_array, col_index_num, [range_lookup]): the value in column
/// col_index_num of the row whose first cell matches; HLOOKUP is the same with rows and columns
/// exchanged. range_lookup is read as a logical; omitted, it is TRUE (the bisection), and blank or
/// given empty, FALSE (an exact match, with wildcards). The index is read as a number and
/// truncated, and checked only after a match: below 1 is #VALUE! (from -2^31 upward), above the
/// table's width (or at or below -2^31) #REF!. A single value given directly is read before the
/// search, its error the result; an array or a reference of indexes is read after a match, an
/// error or non-numeric text in it #REF!, and gives the array of the cells picked in its shape.
/// A table of several areas, a single value that is not a reference, a blank or omitted table,
/// and no match are #N/A. A blank result cell is Empty.
fn vlookup(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(VLOOKUP, services);
    let found = table_lookup(&site, arguments, services, true);
    Site::finish(found.and_then(|value| held_cells(&site, services, value)))
}

fn hlookup(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(HLOOKUP, services);
    let found = table_lookup(&site, arguments, services, false);
    Site::finish(found.and_then(|value| held_cells(&site, services, value)))
}

/// The answer of a function whose result is a value (VLOOKUP, HLOOKUP, LOOKUP) when what it picked
/// is a reference an array of references holds: the referenced cells' values, one cell's alone, a
/// blank one blank, where INDEX and XLOOKUP, whose result may be a reference, give the reference
/// (Excel 16.0.20625, sweep280 whole r6 ref8, 1, 1000 over 10, 10000 in K1:L2:
/// `=VLOOKUP(2,HSTACK({1;2},OFFSET(K1,{0;1},0,1,2)),2,FALSE)` spills 10|10000 and
/// `=TYPE(VLOOKUP(2,HSTACK({1;2},OFFSET(K1,{0;1},0)),2,FALSE))` is 1, `=ISREF(..)` FALSE,
/// `=LOOKUP(9,{1;5},OFFSET(K1,{0;1},0,1,2))` spills 10|10000, `=ISBLANK(VLOOKUP(2,HSTACK({1;2},
/// OFFSET(K8,{0;1},0)),2,FALSE))` TRUE, while `=ISREF(XLOOKUP(2,{1;2},OFFSET(K1,{0;1},0,1,2)))` and
/// `=ISREF(INDEX(HSTACK({1;2},OFFSET(K1,{0;1},0)),2,2))` are TRUE).
fn held_cells(site: &Site<'_>, services: &mut EvalServices<'_>, value: CalcValue) -> Step<CalcValue> {
    let CoreRef::Reference(reference) = value.core_ref() else {
        return Ok(value);
    };
    let [area] = reference.areas() else {
        return Err(site.not_modelled(None));
    };
    let grid = Grid::Area { area: *area, index: 1 };
    if area.cell_count() == 1 {
        return grid.value(site, services, 0, 0);
    }
    let (rows, columns) = (grid.rows(), grid.columns());
    let mut cells = Vec::with_capacity((rows * columns) as usize);
    for row in 0..rows {
        for column in 0..columns {
            cells.push(grid.value(site, services, row, column)?);
        }
    }
    let shape = ArrayShape { rows: rows as usize, cols: columns as usize };
    Ok(CalcValue::array(CalcArray::new(shape, cells).expect("one cell per place")))
}

fn table_lookup(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    vertical: bool,
) -> Step<CalcValue> {
    // The lookup value is read first, as MATCH reads it (`=VLOOKUP(REPT("a",256),A1:C2,1,C1)` is
    // #VALUE! over C1 holding #DIV/0!).
    let key = lookup_key(site, &arguments[0], BlankKey::Zero)?;
    text_limit(key)?;
    let grid = match shape(&arguments[1], 1) {
        Shape::Error(code) => return Err(Exit::Error(code)),
        Shape::Grid(Grid::One(value)) => {
            read_single_text(site, value)?;
            None
        }
        Shape::Areas | Shape::Blank => None,
        Shape::Grid(grid) => Some(grid),
    };
    // A single value given directly is read now; an array, a reference or a LAMBDA after a
    // match (`=VLOOKUP(9,A1:C5,LAMBDA(x,x),FALSE)` is #N/A, a hit #REF!).
    let index = &arguments[2];
    let eager_index = match index.core_ref() {
        _ if index.callable_value().is_some() => None,
        CoreRef::Reference(_) | CoreRef::Array(_) => None,
        _ => Some(index_number(site, 2, index)?),
    };
    let approximate = match arguments.get(3) {
        None => true,
        Some(value) => site.argument(3, coerce::logical(value))?,
    };
    let Some(grid) = grid else {
        return Err(Exit::Error(WorksheetErrorCode::NA));
    };
    let line = if vertical {
        grid.column_line(0)
    } else {
        grid.row_line(0)
    };
    let lotus = services.lotus_evaluation();
    let found = if let (true, Item::Text(units)) = (lotus, key) {
        // As in Lotus 1-2-3, a text is only found where it stands, whatever the fourth argument: over the
        // cells of [`lotus_exact`] `=VLOOKUP("b.x",A4:B6,2)` is row 1 and `=VLOOKUP("c",A4:B6,2,TRUE)`,
        // `=VLOOKUP("B.X",A4:B6,2)`, `=VLOOKUP("B.X",A4:B6,2,FALSE)` and `=VLOOKUP("b*",A4:B6,2,FALSE)` are
        // #VALUE!, HLOOKUP the same.
        lotus_exact(site, services, line, units, false)?
    } else if lotus && approximate {
        lotus_walk(site, services, line, key)?
    } else if approximate {
        bisect_line(site, services, line, key)?
    } else {
        first_hit(site, services, line, &Target::match_family(key))?
    };
    let Some(at) = found else {
        // A number that is not there is #VALUE! under the option too: over 1, 2, 2, 3 `=VLOOKUP(9,J1:K4,2,FALSE)`
        // and `=VLOOKUP(0,J1:K4,2)`.
        return Err(Exit::Error(if lotus { WorksheetErrorCode::Value } else { WorksheetErrorCode::NA }));
    };
    let width = if vertical {
        grid.columns()
    } else {
        grid.rows()
    };
    let pick = |site: &Site<'_>, services: &mut EvalServices<'_>, other: u64| {
        if vertical {
            grid.value(site, services, at, other)
        } else {
            grid.value(site, services, other, at)
        }
    };
    if let Some(number) = eager_index {
        let other = table_offset(number, width)?;
        return pick(site, services, other);
    }
    // An array or a reference of indexes: each is read in turn, row by row, and the first that
    // is not an index decides the result: an error, text that is no number or a LAMBDA #REF!,
    // then the bounds as for one index (a blank cell is 0, #VALUE!). Otherwise the answer holds
    // the cell each picks, in the indexes' shape; one cell of a reference gives its value alone
    // (Excel 16.0.20625, Touchstone 2026-12-12, dc-sm6hg: over 1 2 | 10 20 | <blank> c,
    // `=VLOOKUP(2,A1:C3,{1,3})` spills 2 and a blank, `{4,0}` is #REF!, `{0,4}` #VALUE!,
    // `{1,#NUM!}` and `{1,"abc"}` #REF!, `{1,"2"}` spills 2|20, `=VLOOKUP(2,A1:C3,E1:E2)` over 1
    // and 2 spills 2 over 20, and a miss is #N/A whatever the indexes hold). A reference is read
    // row by row up to its first blank cell, so a large one costs the cells it holds.
    let offset = |value: &CalcValue| -> Step<u64> {
        if value.callable_value().is_some() || matches!(value.core_ref(), CoreRef::Error(_)) {
            return Err(Exit::Error(WorksheetErrorCode::Ref));
        }
        let number = index_number(site, 2, value).map_err(|exit| match exit {
            Exit::Error(_) => Exit::Error(WorksheetErrorCode::Ref),
            fault => fault,
        })?;
        table_offset(number, width)
    };
    let (rows, columns, offsets) = match index.core_ref() {
        CoreRef::Reference(reference) => {
            let [area] = reference.areas() else {
                return Err(Exit::Error(WorksheetErrorCode::Ref));
            };
            let grid = Grid::Area { area: *area, index: 2 };
            let (rows, columns) = (grid.rows(), grid.columns());
            let mut offsets = Vec::new();
            for row in 0..rows {
                let mut next = 0;
                grid.row_line(row).scan(site, services, &mut |at, value| {
                    if at > next {
                        offset(&CalcValue::empty())?;
                    }
                    offsets.push(offset(value)?);
                    next = at + 1;
                    Ok(ControlFlow::Continue(()))
                })?;
                if next < columns {
                    offset(&CalcValue::empty())?;
                }
            }
            if offsets.len() == 1 {
                return pick(site, services, offsets[0]);
            }
            (rows as usize, columns as usize, offsets)
        }
        CoreRef::Array(array) => {
            let shape = array.shape();
            let offsets = array
                .iter_row_major()
                .map(|value| match value.core_ref() {
                    CoreRef::Missing => offset(&CalcValue::empty()),
                    _ => offset(value),
                })
                .collect::<Step<Vec<u64>>>()?;
            (shape.rows, shape.cols, offsets)
        }
        _ => return Err(Exit::Error(WorksheetErrorCode::Ref)),
    };
    let mut cells = Vec::with_capacity(offsets.len());
    for other in offsets {
        cells.push(pick(site, services, other)?);
    }
    Ok(CalcValue::array(
        CalcArray::new(ArrayShape { rows, cols: columns }, cells).expect("one cell per index"),
    ))
}

/// The 0-based column (VLOOKUP) or row (HLOOKUP) an index number picks in a table `width` wide:
/// truncated by Excel's tolerant integer floor; at or below -2^31 or above the width #REF!, below
/// 1 #VALUE! (sweep280 lookup r9 Q1: over a table two wide, -3E9 and -2147483648 are #REF!,
/// -2147483647 and 0 #VALUE!, 2147483648 and 1E10 #REF!, for HLOOKUP too: the floor's x + 2^31 is
/// no unsigned 32-bit index above 0 at or below -2^31).
fn table_offset(number: f64, width: u64) -> Step<u64> {
    let chosen = crate::ported::text_kernels::date_integer_floor(number);
    if chosen <= -2_147_483_648.0 || chosen > width as f64 {
        return Err(Exit::Error(WorksheetErrorCode::Ref));
    }
    if chosen < 1.0 {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    }
    Ok(chosen as u64 - 1)
}

// ---------------------------------------------------------------------------------------------
// LOOKUP.

/// LOOKUP(lookup_value, lookup_vector, [result_vector]): the bisection of the lookup line, and
/// the value at the found position of the result line. With two arguments a grid wider than it is
/// tall is searched in its first row and answered from its last row, any other in its first
/// column and answered from its last column; a third argument gives the result line, which must be
/// one row or one column (a single cell runs along its row). A result line shorter than the found
/// position is #N/A for an array; a reference is read on past its end, blank past the sheet. A
/// lookup or result reference of several areas, and no match, are #N/A; a blank or omitted lookup
/// or result vector is #VALUE! in its argument's turn. A blank result cell is Empty.
fn lookup(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(LOOKUP, services);
    let found = looked_up(&site, arguments, services);
    Site::finish(found.and_then(|value| held_cells(&site, services, value)))
}

fn looked_up(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    // The lookup value is read first, as MATCH reads it.
    let key = lookup_key(site, &arguments[0], BlankKey::Zero)?;
    text_limit(key)?;
    let grid = match shape(&arguments[1], 1) {
        Shape::Error(code) => return Err(Exit::Error(code)),
        Shape::Areas => None,
        Shape::Blank => return Err(Exit::Error(WorksheetErrorCode::Value)),
        Shape::Grid(grid) => Some(grid),
    };
    let result = match arguments.get(2).map(|value| shape(value, 2)) {
        None => None,
        Some(Shape::Error(code)) => return Err(Exit::Error(code)),
        Some(Shape::Areas) => return Err(Exit::Error(WorksheetErrorCode::NA)),
        Some(Shape::Blank) => return Err(Exit::Error(WorksheetErrorCode::Value)),
        Some(Shape::Grid(result)) => Some(result),
    };
    let Some(grid) = grid else {
        return Err(Exit::Error(WorksheetErrorCode::NA));
    };
    let wide = grid.columns() > grid.rows();
    let line = if wide {
        grid.row_line(0)
    } else {
        grid.column_line(0)
    };
    let found = if services.lotus_evaluation() {
        lotus_walk(site, services, line, key)?
    } else {
        bisect_line(site, services, line, key)?
    };
    let Some(at) = found else {
        return Err(Exit::Error(WorksheetErrorCode::NA));
    };
    let Some(result) = result else {
        return if wide {
            grid.value(site, services, grid.rows() - 1, at)
        } else {
            grid.value(site, services, at, grid.columns() - 1)
        };
    };
    let (rows, columns) = (result.rows(), result.columns());
    let along_row = if rows == 1 {
        true
    } else if columns == 1 {
        false
    } else {
        return Err(Exit::Error(WorksheetErrorCode::NA));
    };
    let length = if along_row { columns } else { rows };
    if at >= length {
        return match result {
            // Excel reads on past the reference given, from its first cell down a column and
            // along a row or a single cell, and past the sheet's edge a blank (Excel 16.0.20625,
            // Touchstone 2026-12-12, dc-om0ag: `=LOOKUP(4,{1;2;3;4;5},D1)` is G1,
            // `...,D1:D2)` D4, `...,D1:E1)` G1, `...,G!D1048575:D1048576)` blank). The formula
            // does not follow from that cell when the keys are an array: LOOKUP finds its new value only when it is
            // calculated for another reason (Excel 16.0.20729, engine cases lookuppast-*).
            Grid::Area { area, index } => {
                let first = area.first();
                let (row, column) = if along_row {
                    (u64::from(first.row()), u64::from(first.column()) + at)
                } else {
                    (u64::from(first.row()) + at, u64::from(first.column()))
                };
                match u32::try_from(row)
                    .ok()
                    .zip(u32::try_from(column).ok())
                    .and_then(|(row, column)| CellKey::new(area.sheet(), row, column).ok())
                {
                    Some(key) if matches!(grid, Grid::Area { .. }) => cell_value(site, services, index, key),
                    Some(key) => reader(site, services, index)?.read_unfiled(key).map_err(|Unreadable| {
                        Exit::Fault(FunctionFault::ReferenceUnreadable { id: site.id(), index })
                    }),
                    None => Ok(CalcValue::empty()),
                }
            }
            Grid::Array(_) | Grid::One(_) => Err(Exit::Error(WorksheetErrorCode::NA)),
        };
    }
    let found = if along_row {
        result.value(site, services, 0, at)?
    } else {
        result.value(site, services, at, 0)?
    };
    // An array of references keeps them ([`calc_catalogue::HeldReferences::Kept`]): the one found
    // is read, a range of several cells as its array (Excel 16.0.20625, sweep280 money r9 LK1:
    // `=LOOKUP(2,{1;2;3},OFFSET(B1,{0;1;2},0,2))` spills B2:B3).
    match found.core_ref() {
        CoreRef::Reference(reference) if found.callable_value().is_none() => match reference.areas() {
            [area] if area.cell_count() == 1 => cell_value(site, services, 2, area.first()),
            _ => kit::as_result(site, std::slice::from_ref(&found), 0, services),
        },
        _ => Ok(found),
    }
}

// ---------------------------------------------------------------------------------------------
// INDEX.

/// INDEX(array, row_num, [column_num], [area_num]). Each index is read as a number; a negative
/// one is #VALUE!, a fraction is floored as a date argument is ([`crate::ported::text_kernels::date_integer_floor`]:
/// -0.5 is -1, #VALUE!, and 2.9999999 is 3; sweep280 lookup r9 Q1), and an omitted or blank row_num or column_num is 0,
/// which selects every row or column. area_num, 1 when omitted, picks an area of a reference of
/// several areas; below 1 (an empty area_num included) it is #VALUE!, beyond the areas (or above 1
/// for an array) #REF!. With column_num omitted, row_num indexes the columns of a one-row area or
/// array and the rows of a one-column one; for a reference of more rows and columns it is #REF!,
/// for such an array it selects a whole row. An index beyond the area or array is #REF!. A blank or
/// omitted first argument is #VALUE! before the other arguments are read; then the argument errors
/// come, in order, then the #VALUE! rules, then the #REF! rules.
///
/// A reference gives a reference to the cell, row, column or area selected, so INDEX's result
/// stays a reference; an array gives the element, or the array of the row or column selected; a
/// single value gives either the element or a boxed one-cell row or column.
fn index(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(INDEX, services);
    if lotus_text_index(&arguments[1..], services) {
        return Ok(CalcValue::error(WorksheetErrorCode::Value));
    }
    Site::finish(indexed(&site, arguments, services.whole_arrays()))
}

/// Whether an index is a text on a sheet with the Lotus evaluation option, numeric text included: #VALUE!
/// (Excel 16.0.20625.20232, 2026-12-24: `=CHOOSE("2",7,8,9)` and `=INDEX(A4:A6,"2")`).
fn lotus_text_index(indexes: &[CalcValue], services: &EvalServices<'_>) -> bool {
    services.lotus_evaluation() && indexes.iter().any(|value| matches!(value.core_ref(), CoreRef::Text(_)))
}

/// An index argument: the number it gives, 0 when omitted or blank.
fn selector(site: &Site<'_>, index: usize, value: Option<&CalcValue>) -> Step<f64> {
    match value {
        None => Ok(0.0),
        Some(value) if value.is_missing() || value.is_empty() => Ok(0.0),
        Some(value) => index_number(site, index, value),
    }
}

fn indexed(site: &Site<'_>, arguments: &[CalcValue], whole: bool) -> Step<CalcValue> {
    let source = &arguments[0];
    match source.core_ref() {
        // A LAMBDA is a single value (Excel 16.0.20625, grid 2026-12-16:
        // `=INDEX(LAMBDA(x,x),2,1)` is #REF!).
        _ if source.callable_value().is_some() => {}
        CoreRef::Error(code) => return Err(Exit::Error(code)),
        CoreRef::Empty | CoreRef::Missing => {
            return Err(Exit::Error(WorksheetErrorCode::Value));
        }
        _ => {}
    }
    let row = selector(site, 1, arguments.get(1))?;
    let column_omitted = arguments.len() < 3;
    let column = selector(site, 2, arguments.get(2))?;
    let area_number = match arguments.get(3) {
        None => 1.0,
        Some(value) if value.is_missing() || value.is_empty() => 0.0,
        Some(value) => index_number(site, 3, value)?,
    };
    let value_error = Exit::Error(WorksheetErrorCode::Value);
    let ref_error = || Exit::Error(WorksheetErrorCode::Ref);
    // Excel INDEX takes the x87 floor of x + 2^31 (date_integer_floor) of the row, column and area
    // selectors before bounds checks (dc-ztvv.26.34..43 / cb28 S1d/S2c/S3b).
    let (row, column, area_number) = (
        crate::ported::text_kernels::date_integer_floor(row),
        crate::ported::text_kernels::date_integer_floor(column),
        crate::ported::text_kernels::date_integer_floor(area_number),
    );
    if row < 0.0 || column < 0.0 || area_number < 1.0 {
        return Err(value_error);
    }
    let grid = match source.core_ref() {
        CoreRef::Reference(reference) => {
            let areas = reference.areas();
            if area_number > areas.len() as f64 {
                return Err(ref_error());
            }
            Grid::Area {
                area: areas[area_number as usize - 1],
                index: 0,
            }
        }
        CoreRef::Array(array) => {
            if area_number > 1.0 {
                return Err(ref_error());
            }
            Grid::Array(array)
        }
        _ => {
            if area_number > 1.0 {
                return Err(ref_error());
            }
            Grid::One(source)
        }
    };
    let (rows, columns) = (grid.rows() as f64, grid.columns() as f64);
    // Without column_num, row_num picks a column of a one-row source, the element; any other
    // source gives its whole row row_num, as column_num 0 does: a one-cell array for a
    // one-column array, a reference for a one-column area, and #REF! for an area of several
    // columns (Excel 16.0.20625, 2026-12-16: `=TYPE(INDEX({5;6;7},2))` is 64 as
    // `=TYPE(INDEX({5;6;7},2,0))`, also over SEQUENCE(3) and A1:A3*1 and for an error or text
    // held there, while `=TYPE(INDEX({5,6,7},2))`, `INDEX({5},1)`, `INDEX(5,1)` and
    // `INDEX(A1:A3,2)` are 1). A column of references (OFFSET or INDIRECT lifted over an array)
    // so gives the selected row as an array of one reference, which shows #VALUE! (dc-b1l, Excel
    // 16.0.20527 through Touchstone, 2026-11-16: `=INDEX(OFFSET(A1,{0;1;2},0),2)` is #VALUE!,
    // `=INDEX(OFFSET(A1,{0;1;2},0),2,1)` 2), and a column of held arrays a one-cell array of
    // the selected one (INDEX(INDEX(GROUPBY(...),0,2),1) gives #VALUE!, dc-h9u).
    let (row, column) = if !column_omitted {
        (row, column)
    } else if rows == 1.0 {
        (1.0, row)
    } else if matches!(grid, Grid::Area { .. }) {
        // The row of a one-column area is picked by its row and its one column.
        if columns > 1.0 {
            return Err(ref_error());
        }
        (row, 1.0)
    } else {
        (row, 0.0)
    };
    if row > rows || column > columns {
        return Err(ref_error());
    }
    let (row, column) = (row as u64, column as u64);
    Ok(match grid {
        Grid::Area { area, .. } => {
            let first = area.first();
            let last = area.last();
            let (top, bottom) = match row {
                0 => (first.row(), last.row()),
                n => (first.row() + n as u32 - 1, first.row() + n as u32 - 1),
            };
            let (left, right) = match column {
                0 => (first.column(), last.column()),
                n => (first.column() + n as u32 - 1, first.column() + n as u32 - 1),
            };
            // A cell picked by a row and a column, each written in the formula or left out
            // ([`CalcValue::written`], as OFFSET's height and width), is a cell; one picked by a
            // selector worked out is an area of one cell, and where a selector is 0 the answer keeps
            // the source's kind, so a cell stays a cell and one cell of an area is an area (Excel
            // 16.0.20625, sweep280 lookup r14 A-kind and D-fresh, E2 and G5 constants, shown by
            // `=ROWS(-FORMULATEXT(..))`: INDEX(E2:E2,1,1), INDEX(E2:E2,1), INDEX(E2:E3,1), INDEX(E2,0,0),
            // INDEX(G5,1,0) and INDEX((E2:E2,F2),1,1,2) are cells, INDEX(E2:E2,0,0), INDEX(E2:E2,0),
            // INDEX(G5:H5,0,1), INDEX(G5:G5,1,0) and INDEX((E2:E2,F2),0,0,2) areas: a union holds areas;
            // cfr2 fx-fn-b9u-2, A1:A6 constants: `=ROWS(-FORMULATEXT(INDEX(A1:A2,1,1)))` is 1 but
            // `=ROWS(-FORMULATEXT(INDEX(A1:A2,1+0,1)))` #N/A, and OFFSET by COUNT(U) rows moves
            // INDEX(A1:A6,1+0,1) and INDEX(A1:A6,1,1+0) as the area A1:A1, showing the whole's cell).
            let selected = span(area, (top, left), (bottom, right));
            let written = |index: usize| {
                arguments.get(index).is_none_or(|value| value.is_missing() || value.is_written())
            };
            let picked = row > 0 && column > 0 && written(1) && written(2);
            let cell_source = source.as_reference().is_some_and(ReferenceLike::is_cell);
            CalcValue::reference(if picked || cell_source {
                ReferenceLike::picked(selected)
            } else {
                ReferenceLike::area(selected)
            })
        }
        Grid::Array(array) => select(array, row, column, whole),
        // Excel 20625 (dc-mlhgn): a zero selector keeps even a scalar
        // source as a whole row or column: SUM ignores text in it, and N
        // gives #VALUE!. An array formula reads it as an array of one
        // element (Excel 16.0.20625, eval1 q16: `=LET(z,{1;2}*1,N(INDEX(5,0,0)))` 5).
        Grid::One(value) if row == 0 || column == 0 => {
            let array = CalcArray::from_scalar(value.clone());
            CalcValue::array(if whole { array } else { array.boxed() })
        }
        Grid::One(value) => value.clone(),
    })
}

/// The element at 1-based `row` and `column` of an array, or, where either is 0, the array of
/// every row or column it selects. An array a cell holds is a box, or, where the call reads arrays
/// `whole` ([`EvalServices::whole_arrays`]), the array it is.
fn select(array: &CalcArray, row: u64, column: u64, whole: bool) -> CalcValue {
    let shape = array.shape();
    if row > 0 && column > 0 {
        let value = array
            .get(row as usize - 1, column as usize - 1)
            .expect("an element of the array");
        return match value.core_ref() {
            CoreRef::Missing => CalcValue::empty(),
            CoreRef::Array(held) if value.callable_value().is_none() && !whole => {
                CalcValue::array(held.clone().boxed())
            }
            _ => value.clone(),
        };
    }
    // Taking the whole of an already boxed scalar keeps its exposure,
    // including across nested INDEX calls (dc-mlhgn).
    if array.is_boxed() && array.cell_count() == 1 {
        return CalcValue::array(array.clone());
    }
    let rows: Vec<usize> = match row {
        0 => (0..shape.rows).collect(),
        n => vec![n as usize - 1],
    };
    let columns: Vec<usize> = match column {
        0 => (0..shape.cols).collect(),
        n => vec![n as usize - 1],
    };
    let mut cells = Vec::with_capacity(rows.len() * columns.len());
    for &r in &rows {
        for &c in &columns {
            cells.push(array.get(r, c).expect("an element of the array").clone());
        }
    }
    let selection = CalcArray::new(
        ArrayShape {
            rows: rows.len(),
            cols: columns.len(),
        },
        cells,
    )
    .expect("a selection of the array");
    // Rows or columns of a box taken out of a group's cell are a box, as rows or columns of a
    // reference are a reference; those of a value box are an array (calc-value
    // `CalcArray::value_boxed`; Excel 16.0.20625, sweep280 whole r14 fg1, op2, B the box {9;4} or
    // {6;5}: `=INDEX(B,0,1)` shows 9, `=COUNTA(INDEX(B,0,1)+0)` is 1 and `=N(INDEX(B,0,1))`
    // #VALUE!, while `=SUM(INDEX(B+0,0,1))` is 11).
    CalcValue::array(if array.is_boxed() && !array.is_value_boxed() { selection.boxed() } else { selection })
}

// ---------------------------------------------------------------------------------------------
// CHOOSE.

/// CHOOSE(index_num, value1, [value2], ...): index_num alone is asked for first and read as a
/// number, truncated; below 1 or beyond the values it is #VALUE!, and its error is the result.
/// Then only the chosen value is asked for, and it is the result as it is (a reference stays a
/// reference); an omitted value is Empty. CalcFml lifts the call over an array index_num, one
/// call per element (Excel 16.0.20625, 2026-12-16: `=CHOOSE({1,3},"a","b")` spills a|#VALUE!,
/// `=CHOOSE({2,2},1/0,5)` 5|5), so an array reaching the entry directly is refused.
fn choose(
    arguments: &mut LazyArguments<'_>,
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(CHOOSE, services);
    let selector = arguments.argument(0)?;
    if matches!(selector.core_ref(), CoreRef::Array(_)) {
        return Err(FunctionFault::NotImplemented {
            id: CHOOSE,
            argument: Some(0),
        });
    }
    if lotus_text_index(std::slice::from_ref(&selector), services) {
        return Ok(CalcValue::error(WorksheetErrorCode::Value));
    }
    let n = match index_number(&site, 0, &selector) {
        Ok(n) => n.trunc(),
        Err(exit) => return Site::finish(Err(exit)),
    };
    if n < 1.0 || n > (arguments.count() - 1) as f64 {
        return Ok(CalcValue::error(WorksheetErrorCode::Value));
    }
    arguments.argument(n as usize)
}

// ---------------------------------------------------------------------------------------------
// ROW, COLUMN, ROWS, COLUMNS, AREAS.

/// ROW([reference]): the row number of a reference of one area and one row, and for an area of
/// several rows the column of every row's number (dc-b1l, measured in Excel 16.0.20430 on
/// 2026-10-25: the dynamic-array `=SUM(ROW(B3:B5))` is 12, `=ROWS(ROW(B3:B5))` 3). A legacy
/// formula takes the first of them where Excel writes `@` before the call (`=SUM(@ROW(B3:B5))`
/// is 3), which CalcFml's compile does. A reference of several areas is #REF!, a scalar value is
/// #VALUE! (a LAMBDA too), and an error argument is the result. A computed array keeps its shape,
/// taking the first coordinate of each reference and preserving errors in their cells. Without an
/// argument it is the formula's own row, the caller the host names ([`crate::HostFacts::caller`]:
/// a cell's formula, or the cell a conditional format's formula is placed at, dc-6yw); not
/// modelled when the host names none.
fn row(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(ROW, services);
    Site::finish(position_of(&site, services, arguments, true))
}

/// COLUMN([reference]): ROW for columns; an area of several columns gives the row of every
/// column's number; without an argument, the caller's column.
fn column(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(COLUMN, services);
    Site::finish(position_of(&site, services, arguments, false))
}

// A whole column's array of row numbers is built and placed as any other, so a formula whose
// spill passes the sheet's edge is #SPILL! by the placement check (Excel 16.0.20527, Touchstone
// sheet cases, 2026-11-16, family reference-info: `=ROW(C:D)` at H10 #SPILL!, as `=COLUMN(3:5)`).
fn position_of(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    arguments: &[CalcValue],
    of_row: bool,
) -> Step<CalcValue> {
    let Some(argument) = arguments.first() else {
        let caller = services.host().and_then(|host| host.caller());
        return match caller {
            Some(at) => site.number(f64::from(if of_row { at.row() } else { at.column() })),
            None => Err(site.not_modelled(None)),
        };
    };
    let first_position = |area: GridArea| {
        let first = area.first();
        if of_row { first.row() } else { first.column() }
    };
    // A computed array keeps its shape, each element read by the same rule as the argument
    // itself, and a reference element gives its first row or column (OFFSET's arrays of
    // references, dc-9eucp).
    if let CoreRef::Array(array) = argument.core_ref() {
        let cells = array
            .iter_row_major()
            .map(|value| match one_area(value) {
                Ok(area) => CalcValue::number(f64::from(first_position(area))),
                Err(code) => CalcValue::error(code),
            })
            .collect();
        return Ok(CalcValue::array(CalcArray::new(array.shape(), cells).expect("the array's own shape")));
    }
    let area = one_area(argument).map_err(Exit::Error)?;
    let first = first_position(area);
    let count = if of_row { area.row_count() } else { area.column_count() };
    if count == 1 {
        return site.number(f64::from(first));
    }
    let numbers = (first..first + count)
        .map(|n| CalcValue::number(f64::from(n)))
        .collect();
    let count = count as usize;
    let shape = if of_row {
        ArrayShape { rows: count, cols: 1 }
    } else {
        ArrayShape { rows: 1, cols: count }
    };
    Ok(CalcValue::array(CalcArray::new(shape, numbers).expect("a line of two or more positions")))
}

/// The one area ROW and COLUMN read: a reference of one area; a reference of several areas is
/// #REF!, an error is itself, and any other value #VALUE!, a LAMBDA included (Excel 16.0.20625,
/// 2026-12-16: `=ROW(LAMBDA(x,x))` is #VALUE!, `=ROW(CHOOSE({1,2},SUM,MAX))` and
/// `=COLUMN(CHOOSE({1,2},5,LAMBDA(x,x)))` spill #VALUE! twice).
fn one_area(value: &CalcValue) -> Result<GridArea, WorksheetErrorCode> {
    match value.core_ref() {
        _ if value.callable_value().is_some() => Err(WorksheetErrorCode::Value),
        CoreRef::Error(code) => Err(code),
        CoreRef::Reference(reference) => match reference.areas() {
            [area] => Ok(*area),
            _ => Err(WorksheetErrorCode::Ref),
        },
        _ => Err(WorksheetErrorCode::Value),
    }
}

/// ROWS(array): the rows of a reference's single area or of an array; a single value has one; an
/// error is the result; a reference of several areas is #REF!, and a blank or omitted argument
/// #VALUE!.
fn rows(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(ROWS, services);
    Site::finish(extent(&site, &arguments[0], true))
}

/// COLUMNS(array): ROWS for columns.
fn columns(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(COLUMNS, services);
    Site::finish(extent(&site, &arguments[0], false))
}

fn extent(site: &Site<'_>, argument: &CalcValue, of_rows: bool) -> Step<CalcValue> {
    let count = match argument.core_ref() {
        // A function value is one value (dc-effu3: ROWS(RATE) and COLUMNS(RATE) are 1).
        _ if argument.callable_value().is_some() => 1,
        CoreRef::Reference(reference) => match reference.areas() {
            [area] if of_rows => u64::from(area.row_count()),
            [area] => u64::from(area.column_count()),
            _ => return Err(Exit::Error(WorksheetErrorCode::Ref)),
        },
        CoreRef::Array(array) => {
            let shape = array.shape();
            (if of_rows { shape.rows } else { shape.cols }) as u64
        }
        CoreRef::Error(code) => return Err(Exit::Error(code)),
        CoreRef::Number(_) | CoreRef::Text(_) | CoreRef::Logical(_) => 1,
        CoreRef::Empty | CoreRef::Missing => {
            return Err(Exit::Error(WorksheetErrorCode::Value));
        }
    };
    site.number(count as f64)
}

/// AREAS(reference): the number of areas of a reference; an error is the result, and a value that
/// is not a reference (blank included) is #VALUE!.
fn areas(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(AREAS, services);
    Site::finish(match arguments[0].core_ref() {
        CoreRef::Reference(reference) => site.number(reference.area_count() as f64),
        CoreRef::Error(code) => Err(Exit::Error(code)),
        _ => Err(Exit::Error(WorksheetErrorCode::Value)),
    })
}

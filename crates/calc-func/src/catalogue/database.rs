//! The database functions family fragment ported from OxFunc (functions/database_family.rs at
//! 6fca3518): DAVERAGE, DCOUNT, DCOUNTA, DGET, DMAX, DMIN, DPRODUCT, DSTDEV, DSTDEVP, DSUM, DVAR
//! and DVARP over a database range and a criteria range.
//!
//! The database's first row holds the field labels; the criteria range's first row names fields
//! by label (any case) and each later row is one set of conditions, a record matching when it
//! meets every condition of any row. A criteria cell is read as a criterion of the *IFS functions
//! ([`super::conditional`]), except that text with no operator matches the text that begins with
//! it (empty text: every text cell), an error is read as its spelling, and a blank criteria cell
//! sets no condition; a criteria reference needs a row below its labels. An array given as the
//! database or the criteria lifts the call. The field is a label or a 1-based column number; DCOUNT and DCOUNTA may leave it out to
//! count matching records (a blank cell as the field is #VALUE!). A label the database lacks in the field is #VALUE!. A criteria
//! header that names no field (or is blank) makes its cells computed criteria: a nonzero number or
//! TRUE holds for every record, zero, FALSE, text and errors for none (live Excel, dc-j9k.271-.273).
//!
//! In the field's column, the counts, sums and extremes read numbers and skip text, logicals and
//! blank cells (DCOUNTA counts every cell that is not blank; DCOUNT skips an error cell); the first error in a matching
//! record is the result. DMAX and DMIN of no number are 0, DAVERAGE #DIV/0!; DGET gives the one
//! matching record whose field cell is not blank, #VALUE! for none and #NUM! for several. A record whose verdict is not
//! modelled (see the *IFS criteria) refuses the call. The sums are a sequential left fold in
//! record order, each addition an arithmetic site.

use super::conditional::{Criterion, Match, database_criterion};
use super::aggregate;
use super::kit::{GRID_LIMIT, Grid, fail, grid};
use crate::call::EvalServices;
use crate::kernel::{Exit, Site, Step};
use crate::ported::variance_common::{VarianceDivisor, stdev_from_values, variance_from_values};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};

type W = WorksheetErrorCode;

use calc_catalogue::ported::database::{CODE, ENTRIES as DECLARATIONS};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Average,
    Count,
    CountA,
    Get,
    Max,
    Min,
    Product,
    Stdev,
    StdevP,
    Sum,
    Var,
    VarP,
}

/// A field label's text: text as it is; a number, a logical or an error as their text.
fn label(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<Option<Vec<u16>>> {
    match value.core_ref() {
        CoreRef::Empty | CoreRef::Missing => Ok(None),
        // Excel 16.0.20625 (dc-j9k.528): an error in the label row is a label with the error's text.
        CoreRef::Error(code) => Ok(Some(code.excel_spelling().encode_utf16().collect())),
        _ => Ok(Some(
            site.argument(index, crate::coerce::text(value))?
                .into_owned(),
        )),
    }
}

/// Whether two labels name one field: equal as the comparison operators hold texts, so ß names
/// the field ss and a soft hyphen is passed over (Excel 16.0, 2026-12-16, sweep280 text/crit.txt:
/// DSUM over the labels ss, ß, a soft-hyphen b and Σa finds ss for ß, a soft-hyphen b for ab and
/// Σa for ςa; a criteria label finds its field the same way). `None` where the comparison cannot
/// decide.
fn same_label(a: &[u16], b: &[u16]) -> Option<bool> {
    super::comparison::texts(a, b, super::comparison::Want::Equality)
        .ok()
        .map(std::cmp::Ordering::is_eq)
}

/// The first of `headers` that names the field `name`, refused where the comparison cannot
/// decide a label before it.
fn find_label(site: &Site<'_>, headers: &[Option<Vec<u16>>], name: &[u16]) -> Step<Option<usize>> {
    for (at, header) in headers.iter().enumerate() {
        if let Some(header) = header {
            match same_label(header, name) {
                Some(true) => return Ok(Some(at)),
                Some(false) => {}
                None => return Err(site.not_modelled(None)),
            }
        }
    }
    Ok(None)
}

/// The database's column for a field argument.
fn field(
    site: &Site<'_>,
    value: &CalcValue,
    headers: &[Option<Vec<u16>>],
    optional: bool,
) -> Step<Option<usize>> {
    // The field's error and a LAMBDA field are found before ([`database`]).
    match value.core_ref() {
        // Only an omitted field counts the records; a blank cell is field 0, #VALUE! (Excel 20625,
        // Touchstone 2026-11-26, dc-j9k.555 and .557).
        CoreRef::Missing if optional => Ok(None),
        // Empty text names a blank label cell (Excel 16.0.20625, grid 2026-12-16: over labels
        // blank, 2 and #DIV/0!, `=DGET(B2:D6,"",F2:F3)` reads the first column).
        CoreRef::Text(text) => {
            let units = text.utf16_code_units();
            let found = if units.is_empty() {
                headers.iter().position(|h| h.as_deref().is_none_or(<[u16]>::is_empty))
            } else {
                find_label(site, headers, units)?
            };
            found
                .map(Some)
                .ok_or(Exit::Error(W::Value))
        }
        _ => {
            let n = site.number_argument(1, value)?;
            // The column number is floored with the tolerance of the date arguments: 0.9999999 is
            // column 1 but 0.9999996 is 0, 2.9999999 is column 3 (Excel 20625, Touchstone 2026-11-26).
            let column = crate::ported::text_kernels::date_integer_floor(n);
            if column < 1.0 || column > headers.len() as f64 {
                return fail(W::Value);
            }
            Ok(Some(column as usize - 1))
        }
    }
}

/// One condition of a criteria row: a criterion on a database column, or a computed criterion's
/// fixed truth.
enum Condition {
    Field(usize, Criterion),
    Fixed(bool),
}

/// The records that meet the criteria, by row index below the label row.
fn matching(
    site: &Site<'_>,
    database: &Grid,
    headers: &[Option<Vec<u16>>],
    criteria: &Grid,
    criteria_area: Option<crate::value::GridArea>,
    sv: &mut EvalServices<'_>,
) -> Step<Vec<usize>> {
    let records = database.rows.saturating_sub(1);
    if criteria.rows < 2 {
        return Ok((0..records).collect());
    }
    // Each criteria row: the conditions it sets.
    let mut rows = Vec::new();
    for r in 1..criteria.rows {
        let mut conditions = Vec::new();
        for c in 0..criteria.cols {
            let cell = &criteria.cells[r * criteria.cols + c];
            // A header names a field by its label, an error by its spelling as in the database's
            // label row (Excel 16.0.20625, 2026-12-16: over labels "K", #DIV/0! and blank,
            // `=DGET(A1:C3,"",B1:B2)` with #DIV/0! over #CALC! finds no record: #VALUE!). A header
            // that names no field (or is blank) makes the cell a computed criterion: a blank sets
            // no condition, a nonzero number or TRUE holds for every record, and zero, FALSE,
            // text and an error hold for none (live Excel, dc-j9k.271-.273).
            let column = match label(site, 2, &criteria.cells[c])? {
                Some(name) => find_label(site, headers, &name)?,
                None => None,
            };
            let Some(column) = column else {
                // A formula cell under a non-field header is a per-record computed criterion in
                // Excel; refuse typed rather than collapsing it to one fixed truth (dc-y7tqj).
                if let Some(area) = criteria_area
                    && let Ok(key) = crate::value::CellKey::new(
                        area.sheet(),
                        area.first().row() + r as u32,
                        area.first().column() + c as u32,
                    )
                    && sv.host().and_then(|host| host.is_formula(key)) == Some(true)
                {
                    return Err(site.not_modelled(Some(2)));
                }
                match cell.core_ref() {
                    CoreRef::Empty | CoreRef::Missing => {}
                    CoreRef::Number(n) => conditions.push(Condition::Fixed(n != 0.0)),
                    CoreRef::Logical(on) => conditions.push(Condition::Fixed(on)),
                    _ => conditions.push(Condition::Fixed(false)),
                }
                continue;
            };
            let Some(criterion) = database_criterion(site, 2, cell)? else {
                continue;
            };
            conditions.push(Condition::Field(column, criterion));
        }
        rows.push(conditions);
    }
    let mut found = Vec::new();
    for record in 0..records {
        let mut any = false;
        let mut unknown = false;
        for conditions in &rows {
            let mut verdict = Match::Yes;
            for condition in conditions {
                let (column, criterion) = match condition {
                    Condition::Fixed(true) => continue,
                    Condition::Fixed(false) => {
                        verdict = Match::No;
                        break;
                    }
                    Condition::Field(column, criterion) => (column, criterion),
                };
                let cell = &database.cells[(record + 1) * database.cols + column];
                match criterion_verdict(site, criterion, cell)? {
                    Match::No => {
                        verdict = Match::No;
                        break;
                    }
                    Match::Unknown => verdict = Match::Unknown,
                    Match::Yes => {}
                }
            }
            match verdict {
                Match::Yes => {
                    any = true;
                    break;
                }
                Match::Unknown => unknown = true,
                Match::No => {}
            }
        }
        if any {
            found.push(record);
        } else if unknown {
            return Err(site.not_modelled(Some(2)));
        }
    }
    Ok(found)
}

fn criterion_verdict(site: &Site<'_>, criterion: &Criterion, cell: &CalcValue) -> Step<Match> {
    criterion.verdict(site, 0, cell)
}

/// The database argument as a grid, and whether its last record stands for the blank records
/// below the last held row. A reference is read as the rows down to its last held cell and one
/// blank record for the rows below, which are alike (so a whole column, `$E:$J`, costs what it
/// holds): a field reads only numbers or non-blank cells of its column, DGET included (dc-r526),
/// so they add nothing, and a count of records with no field gets nothing from them when the
/// blank record fails the criteria (Excel 16.0.20625, 2026-12-16: `=DCOUNT(A:C,,F1:F2)` is 1
/// where one record meets K = #N/A). When it meets them, Excel counts the blank records down to
/// the sheet's last used row (`=DCOUNT(A1:B5,,E1:E2)` over a, blank, b is 3 where row 5 is past
/// it, `=DCOUNT(A1:B3,,E1:E2)` 2 and `=DCOUNT(A:C,,K1:K2)` 8), which the host does not say: not
/// modelled.
fn database_grid(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<(Grid, Option<BlankRecords>)> {
    if let CoreRef::Reference(reference) = a[0].core_ref()
        && let [area] = reference.areas()
    {
        let first = area.first();
        let cols = area.column_count() as usize;
        let mut held: Vec<(usize, usize, CalcValue)> = Vec::new();
        let reader = aggregate::reader(site, sv, 0)?;
        aggregate::read_reference(site, reader, reference, 0, &mut |_, key, value| {
            held.push((
                (key.row() - first.row()) as usize,
                (key.column() - first.column()) as usize,
                value.clone(),
            ));
            Ok(())
        })?;
        let held_rows = held.iter().map(|(row, _, _)| row + 1).max().unwrap_or(1);
        let all_rows = area.row_count() as usize;
        let rows = (held_rows + 1).min(all_rows);
        if (rows * cols) as u64 > GRID_LIMIT {
            return Err(site.not_modelled(Some(0)));
        }
        let mut cells = vec![CalcValue::empty(); rows * cols];
        for (row, column, value) in held {
            cells[row * cols + column] = value;
        }
        let grid = Grid {
            rows,
            cols,
            cells,
            held: true,
        };
        let blank = (held_rows < all_rows).then(|| BlankRecords {
            sheet: area.sheet(),
            first: first.row() + held_rows as u32,
            last: area.last().row(),
        });
        return Ok((grid, blank));
    }
    Ok((grid(site, a, 0, sv)?, None))
}

/// The rows of a database below its last held row, which its last record stands for.
struct BlankRecords {
    sheet: crate::value::SheetId,
    first: u32,
    last: u32,
}

impl BlankRecords {
    /// How many of them are records: those down to the sheet's last used row, when the host says
    /// where that is.
    fn below(&self, sv: &mut EvalServices<'_>) -> Option<usize> {
        let used = sv.host()?.last_used_row(self.sheet)?;
        Some(used.min(self.last).saturating_sub(self.first - 1) as usize)
    }
}

/// The call lifted over an array given as the database or the criteria, as the evaluator lifts
/// a value parameter: one call per element, each element a value where a reference is taken
/// (Excel 16.0.20625, 2026-12-16: `=DSUM(IF(TRUE,{"K","V";"a",5}),"V",D1:D2)` spills four
/// #VALUE!, also with #N/A as the field, `{"K",#N/A;"a",5}` keeps its #N/A, and
/// `=DGET(A1:C6,"V",{"K";"x"})` spills two #VALUE!). `None` when neither is an array.
fn lifted(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    kind: Kind,
) -> Step<Option<CalcValue>> {
    let array = |index: usize| a[index].as_array().filter(|_| a[index].callable_value().is_none());
    let shapes = [array(0), array(2)];
    let rows = shapes.iter().flatten().map(|array| array.shape().rows).max();
    let cols = shapes.iter().flatten().map(|array| array.shape().cols).max();
    let (Some(rows), Some(cols)) = (rows, cols) else {
        return Ok(None);
    };
    let mut cells = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        for c in 0..cols {
            let mut call = a.to_vec();
            for (index, held) in [(0, shapes[0]), (2, shapes[1])] {
                let Some(held) = held else { continue };
                let shape = held.shape();
                let at = (if shape.rows == 1 { 0 } else { r }, if shape.cols == 1 { 0 } else { c });
                call[index] = held
                    .get(at.0, at.1)
                    .cloned()
                    .unwrap_or_else(|| CalcValue::error(W::NA));
            }
            cells.push(match database(site, &call, sv, kind) {
                Ok(value) => value,
                Err(Exit::Error(code)) => CalcValue::error(code),
                Err(other) => return Err(other),
            });
        }
    }
    Ok(Some(CalcValue::array(
        crate::value::CalcArray::new(crate::value::ArrayShape { rows, cols }, cells)
            .expect("the lifted arguments' shape"),
    )))
}

fn database(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    kind: Kind,
) -> Step<CalcValue> {
    if let Some(result) = lifted(site, a, sv, kind)? {
        return Ok(result);
    }
    // The arguments are checked in one pass, in Excel's order (Excel 16.0.20625, 2026-12-16):
    // a database that is one value is its error or #VALUE! (`=DGET(IF(TRUE,#DIV/0!),#N/A,E1:E2)`
    // is #DIV/0!, `=DGET(LAMBDA(x,x),#N/A,E1:E2)` #VALUE!); then the field's error, a LAMBDA
    // field read as #VALUE!, then the criteria's error (`=DGET(A1:C1,#N/A,A1:A2)`,
    // `=DGET((A1:A2,B1:B2),#N/A,A1:A2)`, `=DGET(A1:C3,#N/A,A1:A1)` and
    // `=DGET(A1:C3,#N/A,LAMBDA(x,x))` are #N/A, `=DGET(A1:C3,LAMBDA(x,x),#N/A)` #VALUE!,
    // `=DGET(A1:C1,1,#N/A)` and `=DGET(A1:C3,"zz",#N/A)` #N/A); then a database or criteria of
    // several areas or of one row, or criteria that are no reference, are #VALUE!; then the
    // field names its column (`=DGET(A1:C3,,A1:A2)` is #VALUE!, only DCOUNT and DCOUNTA may
    // leave it out).
    let error = |value: &CalcValue| match value.core_ref() {
        _ if value.callable_value().is_some() => None,
        CoreRef::Error(code) => Some(code),
        _ => None,
    };
    if a[0].callable_value().is_some() || a[0].as_reference().is_none() {
        return fail(error(&a[0]).unwrap_or(W::Value));
    }
    if a[1].callable_value().is_some() {
        return fail(W::Value);
    }
    for value in [&a[1], &a[2]] {
        if let Some(code) = error(value) {
            return fail(code);
        }
    }
    for value in [&a[0], &a[2]] {
        let one_area = match value.as_reference().filter(|_| value.callable_value().is_none()) {
            Some(reference) => match reference.areas() {
                [area] => Some(*area),
                _ => None,
            },
            None => None,
        };
        if one_area.is_none_or(|area| area.row_count() == 1) {
            return fail(W::Value);
        }
    }
    let (database, blank_records) = database_grid(site, a, sv)?;
    if database.rows == 0 || database.cols == 0 {
        return fail(W::Value);
    }
    let mut headers = Vec::with_capacity(database.cols);
    for c in 0..database.cols {
        headers.push(label(site, 0, &database.cells[c])?);
    }
    let optional = matches!(kind, Kind::Count | Kind::CountA);
    let column = field(site, &a[1], &headers, optional)?;
    let criteria_area = match a[2].as_reference().map(|reference| reference.areas()) {
        Some([area]) => Some(*area),
        _ => None,
    };
    let criteria = grid(site, a, 2, sv)?;
    let records = matching(site, &database, &headers, &criteria, criteria_area, sv)?;
    let Some(column) = column else {
        let mut count = records.len();
        if let Some(blank) = blank_records.filter(|_| records.last() == Some(&(database.rows - 2))) {
            // The grid's last record is one of them; count them all.
            count = count - 1 + blank.below(sv).ok_or_else(|| site.not_modelled(Some(0)))?;
        }
        return site.number(count as f64);
    };
    let cell = |record: usize| &database.cells[(record + 1) * database.cols + column];
    if kind == Kind::Get {
        // A record whose field cell is blank is not a value to get (Excel 16.0.20625,
        // 2026-12-16: over p 10, two blank records and q with a blank V, a criterion every record
        // meets gets 10 from V and #NUM! from K; the one record "c", blank in Qty, gets #VALUE!).
        let mut held = records
            .iter()
            .map(|&record| cell(record))
            .filter(|value| !matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing));
        return match (held.next(), held.next()) {
            (None, _) => fail(W::Value),
            (Some(value), None) => Ok(value.clone()),
            (Some(_), Some(_)) => fail(W::Num),
        };
    }
    if kind == Kind::CountA {
        let mut count = 0usize;
        for &record in &records {
            if !matches!(cell(record).core_ref(), CoreRef::Empty | CoreRef::Missing) {
                count += 1;
            }
        }
        return site.number(count as f64);
    }
    let mut numbers = Vec::new();
    for &record in &records {
        match cell(record).core_ref() {
            CoreRef::Number(n) => numbers.push(site.argument(0, crate::coerce::operand(n))?),
            // DCOUNT counts numbers and skips an error cell; the other kinds return it (Excel fuzz
            // row fuzz-DCOUNT-r01-000165, dc-j9k.731).
            CoreRef::Error(code) if kind != Kind::Count => return fail(code),
            _ => {}
        }
    }
    match kind {
        Kind::Count => site.number(numbers.len() as f64),
        Kind::Sum => {
            let mut total = 0.0;
            for n in numbers {
                total = site.add(total, n)?;
            }
            site.number(total)
        }
        Kind::Average => {
            if numbers.is_empty() {
                return fail(W::Div0);
            }
            let count = numbers.len() as f64;
            let mut total = 0.0;
            for n in numbers {
                total = site.add(total, n)?;
            }
            site.number(site.divide(total, count)?)
        }
        Kind::Max => site.number(numbers.into_iter().reduce(f64::max).unwrap_or(0.0)),
        Kind::Min => site.number(numbers.into_iter().reduce(f64::min).unwrap_or(0.0)),
        Kind::Product => {
            if numbers.is_empty() {
                return site.number(0.0);
            }
            let mut product = 1.0;
            for n in numbers {
                product = site.multiply(product, n)?;
            }
            site.number(product)
        }
        // DSTDEV and DVAR count their values first: one value is #DIV/0! however large, where
        // STDEV's #NUM! follows an overflowing square (dc-9k8rt, Excel 16.0.20625, Touchstone
        // 2026-12-12: DSTDEV and DVAR of one value from 1.3407807929942597e154 to DBL_MAX).
        Kind::Stdev | Kind::Var if numbers.len() < 2 => fail(WorksheetErrorCode::Div0),
        Kind::Stdev => published(site, stdev_from_values(&numbers, VarianceDivisor::Sample)),
        Kind::StdevP => published(
            site,
            stdev_from_values(&numbers, VarianceDivisor::Population),
        ),
        Kind::Var => published(
            site,
            variance_from_values(&numbers, VarianceDivisor::Sample),
        ),
        Kind::VarP => published(
            site,
            variance_from_values(&numbers, VarianceDivisor::Population),
        ),
        Kind::Get | Kind::CountA => unreachable!("handled above"),
    }
}

fn published(site: &Site<'_>, result: Result<f64, W>) -> Step<CalcValue> {
    site.binary64()?;
    match result {
        Ok(n) => site.number(n),
        Err(code) => fail(code),
    }
}

// Formula entry (dc-mx3x, Excel 16.0.20527, 2026-11-07, Formula2 and Formula alike): each
// function's database takes only an operand that may give a reference (`=DSUM(2,1,B1:B3)`,
// `=DSUM({1,2},1,B1:B3)` and `=DSUM(1+1,1,B1:B3)` are refused, `=DSUM(B1:B3,1,B1:B3)` and
// `=DSUM(INDEX(B1:B3,0),1,B1:B3)` enter, and likewise for the other eleven); the field and the
// criteria take any operand (`=DSUM(B1:B3,1,2)` enters).
// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 daverage |s, a, sv| { database(s, a, sv, Kind::Average) }
    2 dcount |s, a, sv| { database(s, a, sv, Kind::Count) }
    3 dcounta |s, a, sv| { database(s, a, sv, Kind::CountA) }
    4 dget |s, a, sv| { database(s, a, sv, Kind::Get) }
    5 dmax |s, a, sv| { database(s, a, sv, Kind::Max) }
    6 dmin |s, a, sv| { database(s, a, sv, Kind::Min) }
    7 dproduct |s, a, sv| { database(s, a, sv, Kind::Product) }
    8 dstdev |s, a, sv| { database(s, a, sv, Kind::Stdev) }
    9 dstdevp |s, a, sv| { database(s, a, sv, Kind::StdevP) }
    10 dsum |s, a, sv| { database(s, a, sv, Kind::Sum) }
    11 dvar |s, a, sv| { database(s, a, sv, Kind::Var) }
    12 dvarp |s, a, sv| { database(s, a, sv, Kind::VarP) }
}

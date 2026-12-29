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
//! header that names no field (or is blank) makes its cells computed criteria: a formula is worked
//! out for each record ([`crate::CallableInvoker::criterion`]), any other value is the same for
//! all. A nonzero number, TRUE and the text TRUE hold ([`holds`]). The call has a floating-point
//! status ([`crate::FloatStatus`], [`crate::float_status`]): it starts clear, a criterion's result
//! that is Excel's number past the largest raises it (the record fails), the operations its
//! criteria work out meet it, and still raised at the end it skips the arithmetic: the result is
//! what the count of numbers decides (DGET's, DAVERAGE of none and DSTDEV and DVAR of fewer than
//! two #DIV/0!, DSTDEVP and DVARP of one 0), else #NUM!.
//!
//! In the field's column, the counts, sums and extremes read numbers and skip text, logicals and
//! blank cells (DCOUNTA counts every cell that is not blank; DCOUNT skips an error cell); the first error in a matching
//! record is the result. DMAX and DMIN of no number are 0, DAVERAGE #DIV/0!; DGET gives the one
//! matching record whose field cell is not blank, #VALUE! for none and #NUM! for several. A record whose verdict is not
//! modelled (see the *IFS criteria) refuses the call. The sums are a sequential left fold in
//! record order, each addition an arithmetic site.

use super::conditional::{Criterion, Match, database_criterion};
use super::kit::{self, Grid, fail, grid};
use crate::call::{EvalServices, FunctionFault};
use crate::kernel::{Exit, Site, Step};
use crate::ported::variance_common::{VarianceDivisor, stdev_from_values, variance_from_values};
use crate::value::{CalcValue, CellKey, CoreRef, GridArea, ReferenceLike, WorksheetErrorCode};
use crate::FloatStatus;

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
            site.text(index, value)?
                .into_owned(),
        )),
    }
}

/// The longest label that names a field, in UTF-16 code units.
const LABEL_LIMIT: usize = 255;

/// The first of `headers` that names the field `name`, refused where the comparison cannot
/// decide a label before it. Two labels name one field when the comparison operators hold them
/// equal, so ß names the field ss and a soft hyphen is passed over (Excel 16.0, 2026-12-16,
/// sweep280 text/crit.txt: DSUM over the labels ss, ß, a soft-hyphen b and Σa finds ss for ß, a
/// soft-hyphen b for ab and Σa for ςa; a criteria label finds its field the same way), and
/// neither is longer than 255 units (text/r3/labels.txt: a field named by 254 a's and ss is
/// #VALUE! over the label of 254 a's and ß, and so is a 256-unit field over its own label; a
/// criteria label of 256 units names no field, whichever is the longer).
fn find_label(site: &Site<'_>, headers: &[Option<Vec<u16>>], name: &[u16]) -> Step<Option<usize>> {
    if name.len() > LABEL_LIMIT {
        return Ok(None);
    }
    for (at, header) in headers.iter().enumerate() {
        let Some(header) = header.as_deref().filter(|header| header.len() <= LABEL_LIMIT) else {
            continue;
        };
        match super::comparison::texts(header, name, super::comparison::Want::Equality) {
            Ok(order) if order.is_eq() => return Ok(Some(at)),
            Ok(_) => {}
            Err(_) => return Err(site.not_modelled(None)),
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
            let n = site.whole_number_argument(1, value)?;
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

/// One condition of a criteria row: a criterion on a database column, a formula under a heading
/// that names no field, worked out for each record, or another value there, the same for all.
enum Condition {
    Field(usize, Criterion),
    Computed(CellKey),
    Fixed(bool),
}

/// Whether the value of a computed criterion holds: a nonzero number, TRUE or the text TRUE in any
/// case, whether a formula gives it or the cell holds it (Excel 16.0.20625, 2026-12-17: the typed
/// texts TRUE and true hold for every record, `x`, `1` and `TRUE ` for none, nor do an error, a
/// blank or a function). A number below the normal range holds; Excel's number past the largest
/// does not (sweep280 money r11 DB1, DB3: 2^-1074 and -2^-1074 hold for every record;
/// `=IF(A2>2,ROUND(8E+307*2,-308),TRUE)` under a heading that names no field passes only the
/// records it gives TRUE: DSUM 5, DCOUNT 2 over V 2,3,5,7).
fn holds(value: &CalcValue) -> bool {
    match value.core_ref() {
        _ if value.callable_value().is_some() => false,
        CoreRef::Number(_) if value.is_excel_overflow() => false,
        CoreRef::Number(n) => n != 0.0,
        CoreRef::Logical(on) => on,
        CoreRef::Text(text) => {
            String::from_utf16_lossy(text.utf16_code_units()).eq_ignore_ascii_case("TRUE")
        }
        _ => false,
    }
}

/// The conditions each criteria row sets.
fn conditions(
    site: &Site<'_>,
    headers: &[Option<Vec<u16>>],
    criteria: &Grid,
    criteria_area: Option<GridArea>,
    sv: &mut EvalServices<'_>,
) -> Step<Vec<Vec<Condition>>> {
    let mut rows = Vec::new();
    for r in 1..criteria.rows {
        let mut conditions = Vec::new();
        for c in 0..criteria.cols {
            let cell = &criteria.cells[r * criteria.cols + c];
            // A header names a field by its label, an error by its spelling as in the database's
            // label row (Excel 16.0.20625, 2026-12-16: over labels "K", #DIV/0! and blank,
            // `=DGET(A1:C3,"",B1:B2)` with #DIV/0! over #CALC! finds no record: #VALUE!). A header
            // that names no field (or is blank) makes the cell a computed criterion; a blank one
            // sets no condition (live Excel, dc-j9k.271-.273).
            // Empty text names no field either, though a label of the database may be empty text too (Excel
            // 16.0.20729, 2026-12-25: `=DVAR(B1:F3,"",H1:H2)` over the labels B, -18398, "", ... with "" over 3601.3
            // takes every record).
            let column = match label(site, 2, &criteria.cells[c])?.filter(|name| !name.is_empty()) {
                Some(name) => find_label(site, headers, &name)?,
                None => None,
            };
            let Some(column) = column else {
                if let Some(area) = criteria_area
                    && let Ok(key) = CellKey::new(
                        area.sheet(),
                        area.first().row() + r as u32,
                        area.first().column() + c as u32,
                    )
                    && sv.host().and_then(|host| host.is_formula(key)) == Some(true)
                {
                    conditions.push(Condition::Computed(key));
                } else if !matches!(cell.core_ref(), CoreRef::Empty | CoreRef::Missing) {
                    conditions.push(Condition::Fixed(holds(cell)));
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
    Ok(rows)
}

/// The list's records, its rows below the labels down to the sheet's last used row: what a
/// computed criterion sees of the list; `Some(None)` when there is none. `None` when the host does
/// not say where the rows end.
fn list_records(area: GridArea, sv: &mut EvalServices<'_>) -> Option<Option<GridArea>> {
    let sheet = area.sheet();
    let last = sv.host()?.last_used_row(sheet)?.min(area.last().row());
    let first = CellKey::new(sheet, area.first().row() + 1, area.first().column()).ok()?;
    if last < first.row() {
        return Some(None);
    }
    let last = CellKey::new(sheet, last, area.last().column()).ok()?;
    Some(Some(GridArea::new(first, last).ok()?))
}

/// What [`matching`] found: the records, and whether the blank ones below the last held record
/// were asked one by one.
struct Matching {
    records: Vec<usize>,
    blanks_apart: bool,
}

/// The records that meet the criteria, by row index below the label row.
///
/// The last record of `database` may stand for all the blank records below it (`blank`,
/// [`database_grid`]). They are alike to every condition but a computed one, which sees the
/// record's row; with one, and `each_blank`, they are asked one by one and the result holds each
/// that meets the criteria.
#[allow(clippy::too_many_arguments)]
fn matching(
    site: &Site<'_>,
    database: &Grid,
    headers: &[Option<Vec<u16>>],
    criteria: &Grid,
    criteria_area: Option<GridArea>,
    list: Option<GridArea>,
    each_blank: bool,
    status: &FloatStatus,
    sv: &mut EvalServices<'_>,
) -> Step<Matching> {
    let held = database.rows.saturating_sub(1);
    if criteria.rows < 2 {
        return Ok(Matching { records: (0..held).collect(), blanks_apart: false });
    }
    let rows = conditions(site, headers, criteria, criteria_area, sv)?;
    let computed = rows.iter().flatten().any(|c| matches!(c, Condition::Computed(_)));
    let below = if computed {
        let list = list.and_then(|area| list_records(area, sv));
        match list.ok_or_else(|| site.not_modelled(Some(2)))? {
            Some(records) => Some(records),
            None => return Ok(Matching { records: Vec::new(), blanks_apart: true }),
        }
    } else {
        None
    };
    let label = |name: &[u16]| find_label(site, headers, name).map_err(|_| crate::CallAbandoned);
    let blanks_apart = computed && each_blank;
    let records = match below {
        Some(below) if blanks_apart => below.row_count() as usize,
        _ => held,
    };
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
                    Condition::Computed(cell) => {
                        let records = below.expect("read for a computed criterion");
                        let value = match sv.callables() {
                            Some(invoker) => invoker
                                .criterion(*cell, records, record as u32, &label, status)
                                .map_err(|crate::CallAbandoned| site.not_modelled(Some(2)))?,
                            None => None,
                        };
                        let value = value.ok_or_else(|| site.not_modelled(Some(2)))?;
                        // Testing Excel's number past the largest raises the call's status.
                        if value.is_excel_overflow() {
                            status.raise();
                        }
                        if holds(&value) {
                            continue;
                        }
                        verdict = Match::No;
                        break;
                    }
                    Condition::Field(column, criterion) => (column, criterion),
                };
                // A record below the last held one is as blank as it.
                let cell = &database.cells[(record.min(held - 1) + 1) * database.cols + column];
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
    Ok(Matching { records: found, blanks_apart })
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
/// it, `=DCOUNT(A1:B3,,E1:E2)` 2 and `=DCOUNT(A:C,,K1:K2)` 8), which the host says
/// ([`crate::HostFacts::last_used_row`]).
fn database_grid(
    site: &Site<'_>,
    a: &[CalcValue],
    ready: bool,
    sv: &mut EvalServices<'_>,
) -> Step<(Grid, Option<BlankRecords>)> {
    if let CoreRef::Reference(reference) = a[0].core_ref()
        && let [area] = reference.areas()
    {
        let first = area.first();
        let (grid, held_rows) = kit::used_grid(site, a, 0, 1, ready, sv)?;
        let all_rows = area.row_count() as usize;
        let blank = (held_rows < all_rows).then(|| BlankRecords {
            sheet: area.sheet(),
            first: first.row() + held_rows as u32,
            last: area.last().row(),
        });
        return Ok((grid, blank));
    }
    Ok((grid(site, a, 0, sv)?, None))
}

/// [`database_grid`] with the cells that are not worked out yet, by row and column of the grid, left blank. Of the
/// field Excel reads only the records that meet the criteria, so `=DSUM(A1:B4,2,D1:D2)` in B4 is on no circular
/// reference where its own record does not meet them (Excel 16.0.20729, engine case own-cell-left-out).
fn database_ready(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<(Grid, Option<BlankRecords>, Vec<(usize, usize)>)> {
    let area = match (database_grid(site, a, true, sv), a[0].as_reference().map(|reference| reference.areas())) {
        (Err(Exit::Fault(FunctionFault::ReferenceUnreadable { .. })), Some([area])) => *area,
        (read, _) => return read.map(|(grid, blank)| (grid, blank, Vec::new())),
    };
    let cells = std::cell::RefCell::new(Vec::new());
    let read = |sv: &mut EvalServices<'_>, part: GridArea| -> Step<bool> {
        let before = cells.borrow().len();
        let reader = super::aggregate::reader(site, sv, 0)?;
        let read = super::aggregate::read_reference_by(site, reader, &ReferenceLike::area(part), 0, true, &mut |_, key, value| {
            cells.borrow_mut().push((key, value.clone()));
            Ok(())
        });
        match read {
            Err(Exit::Fault(FunctionFault::ReferenceUnreadable { .. })) => {
                cells.borrow_mut().truncate(before);
                Ok(false)
            }
            read => read.map(|()| true),
        }
    };
    // Halve what can't be read until single cells are left.
    let mut unread = Vec::new();
    let mut parts = vec![area];
    while let Some(part) = parts.pop() {
        if read(sv, part)? {
            continue;
        }
        let (first, last) = (part.first(), part.last());
        let key = |row, column| CellKey::new(part.sheet(), row, column).expect("a cell of the database");
        let halves = if first == last {
            unread.push(((first.row() - area.first().row()) as usize, (first.column() - area.first().column()) as usize));
            continue;
        } else if first.column() < last.column() {
            let middle = (first.column() + last.column()) / 2;
            [(first, key(last.row(), middle)), (key(first.row(), middle + 1), last)]
        } else {
            let middle = (first.row() + last.row()) / 2;
            [(first, key(middle, last.column())), (key(middle + 1, first.column()), last)]
        };
        parts.extend(halves.map(|(first, last)| GridArea::new(first, last).expect("a part of the database")));
    }
    let cols = area.column_count() as usize;
    let place = |key: CellKey| ((key.row() - area.first().row()) as usize, (key.column() - area.first().column()) as usize);
    let held: Vec<_> = (cells.into_inner().into_iter())
        .filter(|(_, value)| !matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing))
        .map(|(key, value)| (place(key), value))
        .collect();
    let held_rows = held.iter().map(|((row, _), _)| row + 1).chain(unread.iter().map(|(row, _)| row + 1)).max().unwrap_or(1);
    let rows = (held_rows + 1).min(area.row_count() as usize);
    if rows as u64 * cols as u64 > kit::GRID_LIMIT {
        return Err(site.not_modelled(Some(0)));
    }
    let mut grid = vec![CalcValue::empty(); rows * cols];
    for ((row, column), value) in held {
        grid[row * cols + column] = value;
    }
    let blank = (held_rows < area.row_count() as usize).then(|| BlankRecords {
        sheet: area.sheet(),
        first: area.first().row() + held_rows as u32,
        last: area.last().row(),
    });
    Ok((Grid { rows, cols, cells: grid, held: true }, blank, unread))
}

/// Reads one column of the database, which leaves the wait for its cells that are not worked out yet.
fn read_column(site: &Site<'_>, a: &[CalcValue], column: usize, sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let unreadable = Exit::Fault(FunctionFault::ReferenceUnreadable { id: site.id(), index: 0 });
    let Some([area]) = a[0].as_reference().map(|reference| reference.areas()) else { return Err(unreadable) };
    let at = area.first().column() + column as u32;
    let key = |row| CellKey::new(area.sheet(), row, at).expect("a cell of the database");
    let part = GridArea::new(key(area.first().row()), key(area.last().row())).expect("a column of the database");
    let reader = super::aggregate::reader(site, sv, 0)?;
    super::aggregate::read_reference(site, reader, &ReferenceLike::area(part), 0, &mut |_, _, _| Ok(()))?;
    Err(unreadable)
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

/// The records of `list` that meet `criteria`, both references to one area, as the D functions
/// choose them: counted from 0 below the list's label row, blank records included to the end of
/// the list. Criteria of one row set no condition. Excel's Advanced Filter asks the same.
pub fn records_meeting(
    list: &CalcValue,
    criteria: &CalcValue,
    sv: &mut EvalServices<'_>,
) -> Result<Vec<usize>, FunctionFault> {
    let id = crate::catalogue::catalogue()
        .resolve_surface(calc_catalogue::Notation::Call, "DCOUNT")
        .expect("DCOUNT is in the catalogue")
        .id();
    let site = Site::new(id, sv);
    let area = |index: usize, value: &CalcValue| {
        let reference = value.as_reference().filter(|_| value.callable_value().is_none());
        match reference.map(|reference| reference.areas()) {
            Some([area]) => Ok(*area),
            _ => Err(FunctionFault::NotImplemented { id, argument: Some(index) }),
        }
    };
    let (list_area, criteria_area) = (area(0, list)?, area(2, criteria)?);
    let a = [list.clone(), CalcValue::missing(), criteria.clone()];
    let mut choose = || -> Step<Vec<usize>> {
        let (database, blank_records) = database_grid(&site, &a, false, sv)?;
        let headers = database.cells[..database.cols]
            .iter()
            .map(|cell| label(&site, 0, cell))
            .collect::<Step<Vec<_>>>()?;
        let conditions = grid(&site, &a, 2, sv)?;
        let Matching { mut records, blanks_apart } = matching(
            &site,
            &database,
            &headers,
            &conditions,
            Some(criteria_area),
            Some(list_area),
            true,
            &FloatStatus::criterion(),
            sv,
        )?;
        if !blanks_apart && blank_records.is_some() && records.last() == Some(&(database.rows - 2)) {
            // The grid's last record stands for every one below it.
            records.extend(database.rows - 1..list_area.row_count() as usize - 1);
        }
        Ok(records)
    };
    choose().map_err(|exit| match exit {
        Exit::Fault(fault) => fault,
        Exit::Error(_) => FunctionFault::NotImplemented { id, argument: None },
    })
}

fn database(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    kind: Kind,
) -> Step<CalcValue> {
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
    // A database or criteria in a closed workbook is #VALUE!, as for SUMIF, while SUM reads the values the
    // file keeps (Excel 16.0.20625.20232, 2026-12-24: DSUM, DCOUNTA, DGET and DAVERAGE, either or both closed).
    let closed = [&a[0], &a[2]].into_iter().filter_map(|value| value.as_reference()).any(|reference| {
        reference
            .areas()
            .iter()
            .any(|area| sv.host().is_some_and(|host| host.is_external_sheet(area.sheet())))
    });
    if closed {
        return fail(W::Value);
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
    let (database, blank_records, unread) = database_ready(site, a, sv)?;
    if database.rows == 0 || database.cols == 0 {
        return fail(W::Value);
    }
    let mut headers = Vec::with_capacity(database.cols);
    for c in 0..database.cols {
        headers.push(label(site, 0, &database.cells[c])?);
    }
    let optional = matches!(kind, Kind::Count | Kind::CountA);
    // A field read from one cell names the column its value does, an error the column labelled
    // with that error; a larger reference is no field (Excel 16.0.20625, sweep280 dbf).
    let held_field = match a[1].core_ref() {
        // Not read where its size already says so: `A:Q` is #VALUE! as any two cells are.
        CoreRef::Reference(reference) if matches!(reference.areas(), [area] if area.cell_count() > 1) => {
            return fail(W::Value);
        }
        CoreRef::Reference(_) => {
            let read = grid(site, a, 1, sv)?;
            let [cell] = &read.cells[..] else { return fail(W::Value) };
            Some(match label(site, 1, cell)? {
                Some(text) if matches!(cell.core_ref(), CoreRef::Error(_)) => {
                    CalcValue::text(crate::value::ExcelText::from_utf16_code_units(text))
                }
                _ => cell.clone(),
            })
        }
        _ => None,
    };
    let column = field(site, held_field.as_ref().unwrap_or(&a[1]), &headers, optional)?;
    let criteria_area = match a[2].as_reference().map(|reference| reference.areas()) {
        Some([area]) => Some(*area),
        _ => None,
    };
    let criteria = grid(site, a, 2, sv)?;
    let list_area = match a[0].as_reference().map(|reference| reference.areas()) {
        Some([area]) => Some(*area),
        _ => None,
    };
    // A label or a condition that needs a cell not worked out yet waits for it, or is circular.
    if let Some(&(_, column_of)) = unread.iter().find(|&&(row, at)| row == 0 || Some(at) != column) {
        return read_column(site, a, column_of, sv);
    }
    // A blank record gives a field nothing, so only a count of records asks for each of them.
    let each_blank = column.is_none() && blank_records.is_some();
    // The call's floating-point status ([`crate::float_status`]) starts clear; its criteria raise
    // it and the operations they work out meet it.
    let status = FloatStatus::criterion();
    let Matching { records, blanks_apart } = matching(
        site, &database, &headers, &criteria, criteria_area, list_area, each_blank, &status, sv,
    )?;
    let Some(column) = column else {
        if status.take() {
            return fail(W::Num);
        }
        let mut count = records.len();
        if let Some(blank) = blank_records
            .filter(|_| !blanks_apart && records.last() == Some(&(database.rows - 2)))
        {
            // The grid's last record is one of them; count them all.
            count = count - 1 + blank.below(sv).ok_or_else(|| site.not_modelled(Some(0)))?;
        }
        return site.number(count as f64);
    };
    if unread.iter().any(|&(row, _)| records.contains(&(row - 1))) {
        return read_column(site, a, column, sv);
    }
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
    // Excel's overflow number after another number spoils the count and every sum: the result is
    // #NUM! unless a later record's error is returned first; first among them it passes, and is
    // the sum or the product when it is the only one. DMAX and DMIN order it as any number (Excel
    // 16.0.20625, sweep280 db6.txt, 2026-12-17; lookup r12 A12: over 4, 16, the overflow number and
    // #DIV/0!, DSUM and DPRODUCT are #DIV/0!).
    let mut spoiled = false;
    let mut numbers = Vec::new();
    let mut held = 0usize;
    let mut past_range: Option<CalcValue> = None;
    let mut best: Option<CalcValue> = None;
    for &record in &records {
        let value = cell(record);
        if !matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
            held += 1;
        }
        // What is no finite number is refused, before any kind uses it.
        let checked = |n: f64| if n.is_subnormal() { Ok(n) } else { site.argument(0, crate::coerce::operand(n)) };
        match value.core_ref() {
            CoreRef::Number(n) if matches!(kind, Kind::Max | Kind::Min) => {
                if !value.is_excel_overflow() {
                    checked(n)?;
                }
                let replaces = match best.as_ref().and_then(CalcValue::as_number) {
                    None => true,
                    Some(prior) => {
                        // Bit for bit as MAX and MIN, not to 15 digits as the operators compare:
                        // 2^53 is above 2^53 - 1 (Excel 16.0.20625, dc-7odft).
                        let order = match n.partial_cmp(&prior) {
                            Some(order) => order,
                            None => super::comparison::overflow_numbers(site, n, prior)?,
                        };
                        if kind == Kind::Max { order.is_gt() } else { order.is_lt() }
                    }
                };
                if replaces {
                    best = Some(value.clone());
                }
            }
            CoreRef::Number(n) if value.is_excel_overflow() => {
                spoiled |= !numbers.is_empty();
                past_range = Some(value.clone());
                numbers.push(n);
            }
            CoreRef::Number(n) => numbers.push(checked(n)?),
            // DCOUNT and DCOUNTA pass over an error cell; the other kinds return it (Excel fuzz
            // row fuzz-DCOUNT-r01-000165, dc-j9k.731).
            CoreRef::Error(code) if !matches!(kind, Kind::Count | Kind::CountA) => return fail(code),
            _ => {}
        }
    }
    if spoiled {
        return fail(W::Num);
    }
    // A status still raised at the end makes the result #NUM!, unless the count of numbers decided
    // it before any arithmetic: DAVERAGE of none, DSTDEV and DVAR of fewer than two (#DIV/0!),
    // DSTDEVP and DVARP of one (0); DGET above, which works nothing out (Excel 16.0.20625, sweep280
    // lookup r9 DBX1-DBX3, DB3-again: over records V 2,3,5,7 a criterion that raises it gives DSUM,
    // DCOUNT, DMIN, DPRODUCT and DAVERAGE of one value #NUM!, DSTDEV #DIV/0!, DVARP 0, DGET 2).
    // The raised status works nothing out, so the count's answer is the result: DSTDEVP and DVARP
    // of one 1E+200 are 0 under it, where with the status clear its square overflows to #NUM!
    // (Excel 16.0.20625, cfr2 B02: `=DVARP(A1:B6,"V",G1:G2)` 0, `=DVARP(A1:B6,"V",D1:D2)` #NUM!).
    if status.take() {
        return match kind {
            Kind::Average | Kind::StdevP | Kind::VarP if numbers.is_empty() => fail(W::Div0),
            Kind::Stdev | Kind::Var if numbers.len() < 2 => fail(W::Div0),
            Kind::StdevP | Kind::VarP if numbers.len() == 1 => site.number(0.0),
            _ => fail(W::Num),
        };
    }
    if let Some(past_range) = past_range {
        match kind {
            Kind::Count | Kind::CountA => {}
            Kind::Sum | Kind::Product if numbers.len() == 1 => return Ok(past_range),
            Kind::Stdev | Kind::Var if numbers.len() == 1 => return fail(W::Div0),
            _ => return fail(W::Num),
        }
    }
    match kind {
        Kind::Count => site.number(numbers.len() as f64),
        Kind::CountA => site.number(held as f64),
        Kind::Sum => {
            let mut total = 0.0;
            for n in numbers {
                total = site.add(total, n)?;
            }
            kit::out_with_subnormal(site, Ok(total))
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
            // A mean below the normal range is 0, as AVERAGE's is.
            let mean = site.divide(total, count)?;
            site.number(if mean.is_subnormal() { 0.0 } else { mean })
        }
        Kind::Max | Kind::Min => match best {
            Some(best) if best.is_excel_overflow() => Ok(best),
            Some(best) => kit::out_with_subnormal(site, Ok(best.as_number().expect("a number"))),
            None => site.number(0.0),
        },
        Kind::Product => {
            // As PRODUCT: the first factor as it is, then each product below the normal range is 0.
            let mut factors = numbers.into_iter();
            let mut product = factors.next().unwrap_or(0.0);
            for n in factors {
                product = super::aggregate::times(site, product, n)?;
            }
            kit::out_with_subnormal(site, Ok(product))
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
        Kind::Get => unreachable!("handled above"),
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

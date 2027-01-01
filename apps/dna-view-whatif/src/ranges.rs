//! How sure a person is of an input: a low, a most likely and a high value, in an ordinary table of the workbook
//! called Uncertainty. Excel shows and keeps it, a person can change it there, and its column Now is a formula to the
//! input's cell, so it stays with that cell when rows are put above it.

use crate::model::Input;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{CellFormatting, Change, Evidence, ModelChange, SourceRef, TableShift, query};
use dna_kit::array_text::values as values_of;
use dna_kit::changes::{enter, in_turn, literal, on_new_sheet, once_shown, submit};
use dna_kit::{Live, Session};
use leptos::prelude::*;

pub(crate) const TABLE: &str = "Uncertainty";
const COLUMNS: [&str; 5] = ["Input", "Now", "Low", "Most likely", "High"];
const LABEL: &str = "Change how sure an input is";

/// One row: an input that is not sure.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Unsure {
    pub at: Key,
    /// What it is called in the table. Two inputs with one name move together.
    pub name: String,
    pub low: f64,
    pub likely: f64,
    pub high: f64,
    /// Its cell holds a formula by now, so a value for it would take the place of a calculation.
    pub formula: bool,
    /// Its row on the worksheet.
    pub row: u32,
}

impl Unsure {
    /// Why its three values make no range.
    pub(crate) fn fault(&self) -> Option<String> {
        if self.formula {
            return Some(format!("{}: its cell holds a formula now, so it is no input. Take it out of the table Uncertainty", self.name));
        }
        (!(self.low <= self.likely && self.likely <= self.high && self.low < self.high))
            .then(|| format!("{}: low, most likely and high must go up", self.name))
    }
}

/// The table, as the workbook has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ranges {
    /// Where it stands, with its headers, and the place of each of its columns.
    pub table: Option<(Area, [u32; 5])>,
    pub rows: Vec<Unsure>,
    /// Rows that say nothing the view can use, and why.
    pub faults: Vec<String>,
    /// Another table or name of the workbook is called Uncertainty.
    pub taken: bool,
}

impl Ranges {
    pub(crate) fn of(&self, at: Key) -> Option<&Unsure> {
        self.rows.iter().find(|row| row.at == at)
    }

    /// The ranges, where these cells hold a formula.
    pub(crate) fn beside(mut self, formulas: &std::collections::BTreeSet<Key>) -> Self {
        for row in self.rows.iter_mut().filter(|row| formulas.contains(&row.at)) {
            // One reason is enough.
            if let Some(fault) = row.fault() {
                self.faults.retain(|own| *own != fault);
            }
            row.formula = true;
            self.faults.extend(row.fault());
        }
        self
    }

    /// Those that make a range.
    pub(crate) fn sound(&self) -> impl Iterator<Item = &Unsure> {
        self.rows.iter().filter(|row| row.fault().is_none())
    }
}

/// The table, read again after each change of the workbook. `None` until the first reading.
pub(crate) fn follow(session: Session) -> Memo<Option<Ranges>> {
    let structure = session.following_with_budget::<query::StructureOf>(crate::asking::BUDGET);
    let values = session.following_with_budget::<query::EvaluateDraftPart>(crate::asking::BUDGET);
    let table = Memo::new(move |before: Option<&Option<Result<(Area, [u32; 5]), bool>>>| {
        let Live::Ready(answer) = structure.at(session.stamp().map(|_| query::StructureOf { scope: SourceRef::Workbook })) else {
            return before.copied().flatten();
        };
        let (Evidence::Derived { body, .. } | Evidence::Observed { body, .. }) = answer.body else { return Some(Err(false)) };
        let named = body.ports.iter().map(|port| &port.name).chain(body.values.iter().map(|value| &value.name)).any(|name| name.eq_ignore_ascii_case(TABLE));
        let Some(table) = body.tables.into_iter().find(|table| table.name.eq_ignore_ascii_case(TABLE)) else { return Some(Err(named)) };
        let places: Vec<u32> = COLUMNS.iter().filter_map(|name| {
            table.columns.iter().position(|own| own.eq_ignore_ascii_case(name)).map(|place| table.area.0.3 + place as u32)
        }).collect();
        Some(places.try_into().map(|places| (table.area, places)).map_err(|_| true))
    });
    Memo::new(move |before: Option<&Option<Ranges>>| {
        let table = match table.get()? {
            Ok(table) => table,
            Err(taken) => return Some(Ranges { taken, ..Ranges::default() }),
        };
        let [input, now, low, likely, high] = COLUMNS.map(|column| format!("{TABLE}[{column}]"));
        let formula = format!("=HSTACK({input},IFERROR(FORMULATEXT({now}),\"\"),{low},{likely},{high})");
        let asked = query::EvaluateDraftPart { at: table.0.0, len: formula.encode_utf16().count() - 1, formula, start: 1, calls: false };
        let Live::Ready(answer) = values.at(Some(asked)) else { return before.cloned().flatten() };
        let sheets: Vec<(String, Sheet)> = session.summary()?.sheets.into_iter().map(|sheet| (sheet.name, sheet.sheet)).collect();
        Some(read(table, &values_of(&answer.body.literal), &sheets))
    })
}

fn read(table: (Area, [u32; 5]), values: &[String], sheets: &[(String, Sheet)]) -> Ranges {
    let home = Sheet(table.0.0.0, table.0.0.1);
    let mut ranges = Ranges { table: Some(table), ..Ranges::default() };
    for (row, own) in values.chunks_exact(COLUMNS.len()).enumerate() {
        let [name, formula, low, likely, high] = own else { continue };
        // An empty row is one that a person has not filled yet.
        if formula.is_empty() && (name.is_empty() || name == "0") {
            continue;
        }
        let numbers: Option<Vec<f64>> = [low, likely, high].iter().map(|text| text.parse().ok()).collect();
        match (pointed(formula, home, sheets), numbers.as_deref()) {
            (None, _) => ranges.faults.push(format!("{name}: its cell under Now is no formula to one cell")),
            (_, None) => ranges.faults.push(format!("{name}: low, most likely and high must be numbers")),
            (Some(at), Some([low, likely, high])) if ranges.of(at).is_none() => {
                let row = Unsure { at, name: name.clone(), low: *low, likely: *likely, high: *high, formula: false, row: table.0.0.2 + 1 + row as u32 };
                ranges.faults.extend(row.fault());
                ranges.rows.push(row);
            }
            _ => ranges.faults.push(format!("{name}: another row has the same cell")),
        }
    }
    ranges
}

/// The cell that a formula such as `=Model!B3` or `='My model'!$B$3` stands for.
fn pointed(formula: &str, home: Sheet, sheets: &[(String, Sheet)]) -> Option<Key> {
    let text = formula.strip_prefix('=')?.trim();
    let (sheet, cell) = match text.rsplit_once('!') {
        Some((name, cell)) => {
            let name = name.strip_prefix('\'').and_then(|name| name.strip_suffix('\'')).map_or_else(|| name.to_owned(), |name| name.replace("''", "'"));
            (sheets.iter().find(|(own, _)| own.eq_ignore_ascii_case(&name))?.1, cell)
        }
        None => (home, text),
    };
    let cell = cell.replace('$', "");
    let split = cell.find(|letter: char| !letter.is_ascii_alphabetic())?;
    let column = cell[..split].bytes().try_fold(0_u32, |column, letter| (column < 20_000).then(|| column * 26 + u32::from(letter.to_ascii_uppercase() - b'A') + 1))?;
    let row: u32 = cell[split..].parse().ok().filter(|row| (1..=1_048_576).contains(row))?;
    (1..=16_384).contains(&column).then_some(Key(sheet.0, sheet.1, row, column))
}

fn address(at: Key, sheets: &[(String, Sheet)]) -> Result<String, String> {
    let (name, _) = sheets.iter().find(|(_, sheet)| (sheet.0, sheet.1) == (at.0, at.1)).ok_or("The worksheet of this input is not there.")?;
    Ok(format!("='{}'!{}", name.replace('\'', "''"), crate::reading::address(at)))
}

pub(crate) fn sheets(session: Session) -> Vec<(String, Sheet)> {
    untrack(|| session.summary()).map(|summary| summary.sheets.into_iter().map(|sheet| (sheet.name, sheet.sheet)).collect()).unwrap_or_default()
}

/// The names that the inputs get in the table: each its own, because one name means that they move together.
fn names<'a>(inputs: impl Iterator<Item = &'a Input>, taken: &[String]) -> Vec<String> {
    let mut all: Vec<String> = taken.to_vec();
    inputs.map(|input| {
        let label = input.label.trim();
        let label = if label.is_empty() { crate::reading::address(input.at) } else { label.to_owned() };
        let free = |name: &String| !all.iter().any(|own| own.trim().eq_ignore_ascii_case(name.trim()));
        let name = std::iter::once(label.clone()).chain((2..).map(|number| format!("{label} ({number})"))).find(free).unwrap_or_default();
        all.push(name.clone());
        name
    }).collect()
}

/// What stands in the row of an input. The most likely value is what the input is now, until a person says otherwise.
fn row(sheet: Sheet, row: u32, columns: [u32; 5], name: String, input: &Input, sheets: &[(String, Sheet)]) -> Result<Vec<Change>, String> {
    let at = |column: usize| Key(sheet.0, sheet.1, row, columns[column]);
    let likely = format!("={}{row}", calc_skin::address::column_letters(columns[1]));
    let text = if name.starts_with(['=', '+', '-', '@']) || name.parse::<f64>().is_ok() { format!("'{name}") } else { name };
    Ok(vec![
        enter(at(0), text), enter(at(1), address(input.at, sheets)?),
        literal(at(2), input.low), enter(at(3), likely), literal(at(4), input.high),
    ])
}

fn percents(rows: Vec<Area>) -> Vec<Change> {
    if rows.is_empty() { return Vec::new() }
    vec![Change::Model(ModelChange::FormatCells {
        areas: rows, format: Box::new(CellFormatting { number_format: Some("0.00%".into()), ..Default::default() }),
    })]
}

/// Makes the table, with a row for each of these inputs.
pub(crate) fn make(session: Session, ranges: Option<&Ranges>, inputs: Vec<Input>) -> Result<(), String> {
    const MAKE: &str = "Give inputs a range";
    // Known before a worksheet is made for nothing.
    if ranges.is_some_and(|ranges| ranges.taken) {
        return Err("What-if keeps the ranges in a table called Uncertainty, and this workbook has another table or name called that. Give it another name first.".into());
    }
    if inputs.is_empty() {
        return Err("Choose an input first.".into());
    }
    let sheets = sheets(session);
    let columns = [1, 2, 3, 4, 5];
    // Whether each can be written is known before the worksheet is there.
    for input in &inputs {
        address(input.at, &sheets)?;
    }
    let back = dna_kit::changes::back_to(session);
    let made = StoredValue::new(None::<Sheet>);
    let (last, share) = (inputs.len() as u32 + 1, inputs.iter().enumerate().filter(|(_, input)| input.text.ends_with('%')).map(|(row, _)| row as u32 + 2).collect::<Vec<_>>());
    let rest = once_shown(session, move || {
        let sheet = made.get_value().ok_or("The new worksheet is not there.")?;
        let at = |row, column| Key(sheet.0, sheet.1, row, column);
        let table = Change::Model(ModelChange::CreateTable {
            selected: Area(at(1, 1), at(last, 5)), headers: true, style: None, name: Some(TABLE.into()),
        });
        let shares = percents(share.into_iter().map(|row| Area(at(row, 2), at(row, 5))).collect());
        in_turn(session, MAKE, [vec![table], shares].into_iter().filter(|batch| !batch.is_empty()).collect(), Box::new(back))
    });
    on_new_sheet(session, TABLE, MAKE, move |sheet, _| {
        made.set_value(Some(sheet));
        let names = names(inputs.iter(), &[]);
        COLUMNS.iter().enumerate().map(|(column, name)| enter(Key(sheet.0, sheet.1, 1, column as u32 + 1), *name))
            .chain(inputs.iter().zip(names).enumerate().flat_map(|(at, (input, name))| row(sheet, at as u32 + 2, columns, name, input, &sheets).unwrap_or_default()))
            .collect()
    }, rest)
}

/// Puts one more input in the table.
pub(crate) fn add(session: Session, ranges: &Ranges, input: &Input) -> Result<(), String> {
    let (Area(first, last), columns) = ranges.table.ok_or("The table Uncertainty is not there.")?;
    let taken: Vec<String> = ranges.rows.iter().map(|row| row.name.clone()).collect();
    let name = names(std::iter::once(input), &taken).remove(0);
    let (sheet, new) = (Sheet(first.0, first.1), last.2 + 1);
    // The new row moves what stands under the table, and the input can stand there.
    let mut input = input.clone();
    if (input.at.0, input.at.1) == (last.0, last.1) && input.at.2 > last.2 && (first.3..=last.3).contains(&input.at.3) {
        input.at.2 += 1;
    }
    let input = &input;
    let below = Area(Key(last.0, last.1, last.2, first.3), Key(last.0, last.1, last.2, first.3));
    let mut changes = vec![Change::Model(ModelChange::ShiftTable { selected: below, shift: TableShift::RowBelow })];
    changes.extend(row(sheet, new, columns, name, input, &sheets(session))?);
    let share = if input.text.ends_with('%') { percents(vec![Area(Key(sheet.0, sheet.1, new, columns[1]), Key(sheet.0, sheet.1, new, columns[4]))]) } else { vec![] };
    in_turn(session, LABEL, [changes, share].into_iter().filter(|batch| !batch.is_empty()).collect(), Box::new(|| {}))
}

/// Takes an input out: it is sure again. A table keeps one row, so the last input leaves an empty one.
pub(crate) fn remove(session: Session, ranges: &Ranges, at: Key) -> Result<(), String> {
    let ((Area(first, last), columns), own) = ranges.table.zip(ranges.of(at)).ok_or("This input is not in the table Uncertainty.")?;
    let cell = |column| Key(first.0, first.1, own.row, column);
    let changes = if last.2 > first.2 + 1 {
        vec![Change::Model(ModelChange::ShiftTable { selected: Area(cell(first.3), cell(first.3)), shift: TableShift::DeleteRows })]
    } else {
        columns.into_iter().map(|column| enter(cell(column), "")).collect()
    };
    submit(session, LABEL, changes, || {})
}

/// The three values that a person can give.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Side { Low, Likely, High }

/// Writes a new value in the table. Without one, the most likely value follows the input's cell again.
pub(crate) fn set(session: Session, ranges: &Ranges, at: Key, values: &[(Side, Option<f64>)]) -> Result<(), String> {
    let ((Area(first, _), columns), own) = ranges.table.zip(ranges.of(at)).ok_or("This input is not in the table Uncertainty.")?;
    let changes = values.iter().map(|(side, value)| {
        let cell = |column: usize| Key(first.0, first.1, own.row, columns[column]);
        match (side, value) {
            (Side::Low, Some(value)) => Ok(literal(cell(2), *value)),
            (Side::High, Some(value)) => Ok(literal(cell(4), *value)),
            (Side::Likely, Some(value)) => Ok(literal(cell(3), *value)),
            (Side::Likely, None) => Ok(enter(cell(3), format!("={}{}", calc_skin::address::column_letters(columns[1]), own.row))),
            _ => Err("Type a number, or take the input out of the table.".to_owned()),
        }
    }).collect::<Result<_, _>>()?;
    submit(session, LABEL, changes, || {})
}

/// The formula whose value is a table of draws: a row for each run from 1, a column for each input.
pub(crate) fn draws(rows: &[Unsure], runs: usize) -> String {
    let columns: Vec<String> = rows.iter().map(|row| {
        format!("DNACALC.UNCERTAIN(\"{}\",{},{},{},SEQUENCE({runs}))", row.name.replace('"', "\"\""), row.low, row.likely, row.high)
    }).collect();
    format!("=HSTACK({})", columns.join(","))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_says_which_cell_it_is_about() {
        let sheets = [("Model".to_owned(), Sheet(0, 1)), ("Bob's model".to_owned(), Sheet(0, 2))];
        let at = |text| pointed(text, Sheet(0, 9), &sheets);
        assert_eq!(at("=Model!B3"), Some(Key(0, 1, 3, 2)));
        assert_eq!(at("='Bob''s model'!$AA$12"), Some(Key(0, 2, 12, 27)));
        assert_eq!(at("=C4"), Some(Key(0, 9, 4, 3)));
        for text in ["", "=2*3", "=Model!B3*2", "=Gone!B3", "=Price", "=A0", "=XFE1"] {
            assert_eq!(at(text), None, "{text}");
        }
        assert_eq!(address(Key(0, 2, 12, 27), &sheets).unwrap(), "='Bob''s model'!AA12");
    }

    #[test]
    fn a_table_keeps_what_it_can_use_and_says_what_not() {
        let sheets = [("Model".to_owned(), Sheet(0, 1))];
        let table = (Area(Key(0, 9, 1, 1), Key(0, 9, 6, 5)), [1, 2, 3, 4, 5]);
        let values = ["Price", "=Model!B3", "36", "40", "44", "Rate", "", "1", "2", "3", "", "", "", "", "", "Cost", "=Model!B4", "9", "8", "10", "Again", "=Model!B3", "1", "2", "3"];
        let ranges = read(table, &values.map(str::to_owned), &sheets);
        assert_eq!(ranges.rows.iter().map(|row| (row.name.as_str(), row.row)).collect::<Vec<_>>(), [("Price", 2), ("Cost", 5)]);
        assert_eq!(ranges.sound().count(), 1);
        assert_eq!(ranges.faults.len(), 3);
    }

    #[test]
    fn a_name_is_given_once() {
        let input = |label: &str| Input { at: Key(0, 1, 7, 2), label: label.into(), now: 1.0, text: "1".into(), low: 0.0, high: 2.0, own: false, whole: false };
        let inputs = [input("Growth"), input("growth "), input("")];
        assert_eq!(names(inputs.iter(), &["Price".into()]), ["Growth", "growth (2)", "B7"]);
    }
}

//! Data > Consolidate: ranges of the workbook brought together into one, by their positions or by their labels.
//!
//! Microsoft's page "Consolidate data in multiple worksheets" states both ways: by position the ranges have the same
//! layout; with labels in the top row or the left column, cells whose labels match are brought together, and a label
//! that only one range has gets a row or a column of its own.

use crate::{CellEdit, HostSession};
use calc_session_types::SubtotalFunction;
use calc_session_types::address::{column_letters, quoted_sheet};
use calc_value::{CalcValue, CellKey, GridArea};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// The most cells one command reads.
const MOST_CELLS: u64 = 100_000;
/// Arguments of one function.
const MOST_ARGUMENTS: usize = 255;

/// What the Consolidate dialog asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Consolidation {
    pub function: SubtotalFunction,
    pub sources: Vec<GridArea>,
    /// The first row of each range holds labels.
    pub top_labels: bool,
    /// The first column of each range holds labels.
    pub left_labels: bool,
}

/// The rows or the columns of the result: each has a label, or its place in the ranges.
#[derive(Default)]
struct Lines {
    places: BTreeMap<String, u32>,
    /// The cell whose value labels each line.
    labels: Vec<CellKey>,
}

impl Lines {
    fn place(&mut self, key: String, label: CellKey) -> u32 {
        *self.places.entry(key).or_insert_with(|| {
            self.labels.push(label);
            self.labels.len() as u32 - 1
        })
    }
}

/// The cells that come together in one cell of the result.
#[derive(Default)]
struct Group {
    cells: Vec<CellKey>,
    /// One of them holds a number or an error value.
    counts: bool,
}

fn function_name(function: SubtotalFunction) -> &'static str {
    match function {
        SubtotalFunction::Sum => "SUM",
        SubtotalFunction::Count => "COUNTA",
        SubtotalFunction::Average => "AVERAGE",
        SubtotalFunction::Max => "MAX",
        SubtotalFunction::Min => "MIN",
        SubtotalFunction::Product => "PRODUCT",
        SubtotalFunction::CountNumbers => "COUNT",
        SubtotalFunction::StdDev => "STDEV",
        SubtotalFunction::StdDevP => "STDEVP",
        SubtotalFunction::Var => "VAR",
        SubtotalFunction::VarP => "VARP",
    }
}

/// What the cell shows; nothing for an empty one.
fn value_of(cell: &crate::ProjectedCell) -> Result<Option<Cow<'_, CalcValue>>, String> {
    if matches!(cell.value(), crate::ProjectedValue::Empty) {
        return Ok(None);
    }
    let value = cell.value().shown().ok_or("A cell of the source ranges has no result: it is still being calculated, or DNA Calc cannot calculate it.")?;
    Ok(Some(value).filter(|value| !value.is_empty()))
}

impl HostSession {
    /// The edits that write the consolidated ranges from `to` on. A cell for which no range holds data stays as it is.
    pub fn prepare_consolidate(&self, to: CellKey, asked: &Consolidation) -> Result<Vec<CellEdit>, String> {
        let host = self.host();
        if asked.sources.is_empty() {
            return Err("No data was consolidated.".into());
        }
        if asked.sources.iter().map(|area| area.cell_count()).sum::<u64>() > MOST_CELLS {
            return Err("The source ranges hold more than 100,000 cells.".into());
        }
        let mut rows = Lines::default();
        let mut columns = Lines::default();
        let mut groups = BTreeMap::<(u32, u32), Group>::new();
        for source in &asked.sources {
            let first = source.first();
            let cells = (first.row()..=source.last().row())
                .flat_map(|row| (first.column()..=source.last().column()).map(move |column| (row, column)))
                .map(|(row, column)| CellKey::new(first.sheet(), row, column).expect("inside the range"))
                .collect();
            let page = crate::project(host, &crate::ProjectionRequest { cells }).map_err(|error| error.to_string())?;
            let width = source.column_count();
            let cell = |row: u32, column: u32| {
                &page.cells()[((row - first.row()) * width + (column - first.column())) as usize]
            };
            // A label without a result is no blank one: it could be any.
            let label = |row, column| value_of(cell(row, column)).map(|_| crate::shown_text(host, cell(row, column)).to_lowercase());
            let body = (first.row() + u32::from(asked.top_labels), first.column() + u32::from(asked.left_labels));
            let own_columns: Vec<u32> = (body.1..=source.last().column()).map(|column| {
                let key = if asked.top_labels { label(first.row(), column)? } else { format!("{:05}", column - body.1) };
                Ok(columns.place(key, cell(first.row(), column).at()))
            }).collect::<Result<_, String>>()?;
            for row in body.0..=source.last().row() {
                let key = if asked.left_labels { label(row, first.column())? } else { format!("{:07}", row - body.0) };
                let place = rows.place(key, cell(row, first.column()).at());
                for (column, own) in (body.1..).zip(&own_columns) {
                    let read = cell(row, column);
                    let Some(value) = value_of(read)? else { continue };
                    let group = groups.entry((place, *own)).or_default();
                    group.counts |= value.as_number().is_some() || value.as_error().is_some();
                    group.cells.push(read.at());
                }
            }
        }
        let (down, right) = (u32::from(asked.top_labels), u32::from(asked.left_labels));
        let at = |row: u32, column: u32| {
            CellKey::new(to.sheet(), to.row() + row, to.column() + column).map_err(|_| "The result does not fit on the worksheet.".to_owned())
        };
        let mut edits = Vec::new();
        let mut label = |place: CellKey, from: CellKey| -> Result<(), String> {
            let page = crate::project(host, &crate::ProjectionRequest { cells: vec![from] }).map_err(|error| error.to_string())?;
            if let Some(input) = value_of(&page.cells()[0])?.and_then(|value| crate::copy::value_input(&value)) {
                edits.push(CellEdit::Set { at: place, input });
            }
            Ok(())
        };
        if asked.top_labels {
            for (index, from) in (0..).zip(&columns.labels) {
                label(at(0, index + right)?, *from)?;
            }
        }
        if asked.left_labels {
            for (index, from) in (0..).zip(&rows.labels) {
                label(at(index + down, 0)?, *from)?;
            }
        }
        let names: BTreeMap<_, _> = host.model().sheets().iter()
            .map(|sheet| (sheet.id(), quoted_sheet(&sheet.name().text().to_string_lossy()))).collect();
        for ((row, column), group) in groups {
            if !group.counts && asked.function != SubtotalFunction::Count {
                continue;
            }
            if group.cells.len() > MOST_ARGUMENTS {
                return Err("More than 255 cells have the same labels.".into());
            }
            let place = at(row + down, column + right)?;
            let cells: Vec<String> = group.cells.iter()
                .map(|cell| format!("{}!{}{}", names[&cell.sheet()], column_letters(cell.column()), cell.row())).collect();
            let value = host.evaluate_formula_text(&format!("{}({})", function_name(asked.function), cells.join(",")), place)?;
            let input = crate::copy::value_input(&value).ok_or("The result cannot be written into a cell.")?;
            edits.push(CellEdit::Set { at: place, input });
        }
        if edits.is_empty() {
            return Err("No data was consolidated.".into());
        }
        Ok(edits)
    }
}

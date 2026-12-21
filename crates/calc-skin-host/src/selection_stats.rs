//! Excel's status-bar figures over the selection (dc-a8h40): Average, Count, Numerical Count,
//! Minimum, Maximum and Sum of the values the cells show.
use crate::{Refusal, State, invalid, query::QueryWork};
use calc_host::value::{CalcValue, CellKey, CoreRef, GridArea};
use calc_host::{ProjectedValue, ProjectionRequest};
use calc_skin::SelectionStats;
use std::collections::BTreeSet;

/// A selection this size or smaller is read cell by cell, so spilled values count too; a larger
/// one reads the cells that hold an input (and legacy arrays and data tables).
const DENSE_CELLS: u64 = 65_536;

pub(crate) fn stats(state: &State, areas: &[GridArea], meter: &mut QueryWork) -> Result<SelectionStats, Refusal> {
    let Some(first) = areas.first() else {
        return Err(invalid("Select worksheet cells first."));
    };
    if areas.iter().any(|area| area.sheet() != first.sheet()) {
        return Err(invalid("Select cells on one worksheet."));
    }
    let size = areas.iter().fold(0u64, |n, area| n.saturating_add(area.cell_count()));
    let mut cells = BTreeSet::new();
    if size <= DENSE_CELLS {
        for area in areas {
            for row in area.first().row()..=area.last().row() {
                for column in area.first().column()..=area.last().column() {
                    meter.work(1, 0, 0)?;
                    if let Ok(at) = CellKey::new(area.sheet(), row, column) {
                        cells.insert(at);
                    }
                }
            }
        }
    } else {
        let scope = calc_skin::SourceRef::Cells {
            sheet: calc_skin::grid::Sheet::of(first.sheet()),
            areas: areas.iter().copied().map(calc_skin::grid::Area::of).collect(),
        };
        for (_, found) in crate::survey::scoped_cells(state, &scope, meter)? {
            cells.extend(found);
        }
    }
    let held = state.session();
    let page = calc_host::project(held.host(), &ProjectionRequest { cells: cells.into_iter().collect() })
        .map_err(|error| invalid(error.to_string()))?;
    let mut stats = SelectionStats::default();
    let mut sum = 0.0f64;
    let (mut min, mut max) = (None::<f64>, None::<f64>);
    for item in page.cells() {
        meter.work(0, 0, 0)?;
        let cached;
        let value = match item.value() {
            ProjectedValue::Literal(value) | ProjectedValue::Calculated { value, .. } => value,
            ProjectedValue::FileCached(file) => {
                cached = file.value().to_value();
                &cached
            }
            _ => continue,
        };
        let value: &CalcValue = match value.core_ref() {
            CoreRef::Array(array) => match array.get(0, 0) {
                Some(value) => value,
                None => continue,
            },
            _ => value,
        };
        match value.core_ref() {
            CoreRef::Empty | CoreRef::Missing => continue,
            CoreRef::Number(number) => {
                stats.numbers += 1;
                sum += number;
                min = Some(min.map_or(number, |least: f64| least.min(number)));
                max = Some(max.map_or(number, |most: f64| most.max(number)));
            }
            CoreRef::Error(_) => stats.errors = true,
            _ => {}
        }
        stats.count += 1;
    }
    stats.sum = sum.to_bits();
    stats.min = min.map(f64::to_bits);
    stats.max = max.map(f64::to_bits);
    if stats.numbers > 0 {
        let profile = held.host().options().locale.clone()
            .or_else(|| calc_host::FormatProfile::for_culture("en-US"))
            .ok_or_else(|| invalid("The workbook's number format culture is unavailable."))?;
        let text = |value: f64| calc_func::general_format(&profile, value);
        stats.text = calc_skin::SelectionStatsText {
            average: text(sum / stats.numbers as f64),
            min: min.map(text).unwrap_or_default(),
            max: max.map(text).unwrap_or_default(),
            sum: text(sum),
        };
    }
    Ok(stats)
}

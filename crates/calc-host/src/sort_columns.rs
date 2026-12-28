//! A sort from left to right (dc-1g3je): the columns of a range in the order of the values in its key rows. What would
//! have to go along with a column besides its cells (notes, links, tables, arrays) is refused.

use crate::actions::{evaluate_shown, file_call_name, sort_formula_supported, sort_label};
use crate::{CellEdit, HostState};
use calc_value::{CellKey, CoreRef, GridArea};
use std::collections::BTreeSet;

/// The edits that sort `area` by `keys`, each a cell of its row and whether it goes downwards. With `header` the first
/// column stays.
pub(crate) fn prepare(host: &HostState, area: GridArea, keys: &[(CellKey, bool)], header: bool) -> Result<Vec<CellEdit>, String> {
    let sheet = area.sheet();
    let first = area.first().column() + u32::from(header);
    if first > area.last().column() {
        return Err("Select at least one data column beside the header".into());
    }
    let rows: BTreeSet<_> = keys.iter().map(|(at, _)| at.row()).collect();
    if keys.len() > 32 || rows.len() != keys.len()
        || keys.iter().any(|(at, _)| at.sheet() != sheet || !(area.first().row()..=area.last().row()).contains(&at.row()))
    {
        return Err("The sort reference is not valid.".into());
    }
    let kept: Vec<CellKey> = keys.iter().filter_map(|(at, _)| CellKey::new(sheet, at.row(), first).ok()).collect();
    let area = crate::actions::sortable_part(host, area, false, &kept);
    let corner = |row, column| CellKey::new(sheet, row, column).map_err(|error| error.to_string());
    let data = GridArea::new(corner(area.first().row(), first)?, area.last()).map_err(|error| error.to_string())?;
    keeps_nothing_else(host, data)?;
    let width = data.column_count();
    if width < 2 {
        return Ok(Vec::new());
    }
    let sources = order(host, data, keys)?;
    let band = |column| GridArea::new(corner(data.first().row(), column)?, corner(data.last().row(), column)?).map_err(|error| error.to_string());
    let mut edits = Vec::new();
    for (from, to) in sources.into_iter().zip(first..) {
        if from == to {
            continue;
        }
        for row in data.first().row()..=data.last().row() {
            let at = corner(row, from)?;
            if let Some(crate::CellInput::Formula(formula)) = host.model().cell(at)
                && !sort_formula_supported(formula)
            {
                return Err(unavailable("a formula that names a span of sheets"));
            }
        }
        edits.extend(crate::CopySnapshot::sorted_edits(host, band(from)?, band(to)?).map_err(|error| error.to_string())?);
    }
    Ok(edits)
}

fn unavailable(detail: &str) -> String {
    format!("Sorting {detail} from left to right is not modelled (dc-1g3je); nothing was changed")
}

/// Refuses cells with something that a sort would have to move besides them.
fn keeps_nothing_else(host: &HostState, data: GridArea) -> Result<(), String> {
    let sheet = data.sheet();
    let definitions = host.model().definitions();
    let meets = |area: &GridArea| area.intersection(data).is_some();
    crate::copy::check_destination_bounds(host, data).map_err(|error| error.to_string())?;
    if host.merged_areas(sheet).iter().any(meets) {
        return Err(unavailable("merged cells"));
    }
    if definitions.tables().iter().any(|table| meets(&table.area)) {
        return Err(unavailable("a table"));
    }
    if definitions.arrays_meeting(data).next().is_some() || host.engine.spills().any(|spill| meets(&spill.area())) {
        return Err(unavailable("array formulas"));
    }
    if definitions.unloaded_in(data).next().is_some() || definitions.text_sources().keys().any(|at| data.contains(*at)) {
        return Err(unavailable("cells whose content was not read"));
    }
    if definitions.review_notes(sheet).iter().any(|note| data.contains(note.at)) || definitions.review_links(sheet).iter().any(|link| meets(&link.area)) {
        return Err(unavailable("cells with notes or links"));
    }
    if host.sheet_geometry(sheet).is_some_and(|geometry| {
        geometry.columns.iter().any(|span| span.hidden && span.first <= data.last().column() && span.last >= data.first().column())
    }) {
        return Err(unavailable("hidden columns"));
    }
    if !crate::copy_metadata::conditional_sort_supported(host, sheet, Some(data)) || !definitions.conditional_rules(sheet).is_empty() {
        return Err(unavailable("a sheet with conditional formatting"));
    }
    Ok(())
}

/// The columns in their new order. Empty cells come last in both directions, and equal ones keep their order.
fn order(host: &HostState, data: GridArea, keys: &[(CellKey, bool)]) -> Result<Vec<u32>, String> {
    let (first, last, width) = (data.first().column(), data.last().column(), data.column_count());
    let cells = keys.iter().flat_map(|(at, _)| (first..=last).map(|column| CellKey::new(data.sheet(), at.row(), column).expect("in the range"))).collect();
    let page = crate::project(host, &crate::ProjectionRequest { cells }).map_err(|error| error.to_string())?;
    if page.cells().iter().any(|cell| !matches!(cell.value(), crate::ProjectedValue::Empty) && cell.value().shown().is_none()) {
        return Err(unavailable("keys without current calculated values"));
    }
    let numbers = format!("{}(1,{width})", file_call_name(calc_catalogue::ported::arrays::SEQUENCE));
    let mut formula = format!("{}({numbers}", file_call_name(calc_catalogue::ported::arrays::SORTBY));
    for (at, descending) in keys {
        let range = format!("{}:{}", sort_label(first, at.row()), sort_label(last, at.row()));
        let direction = if *descending { -1 } else { 1 };
        formula.push_str(&format!(",ISBLANK({range}),1,IFERROR({range},NA()),{direction}"));
    }
    formula.push_str(&format!(",{numbers},1)"));
    let value = evaluate_shown(host, &formula, data.first()).map_err(|error| format!("Sort could not calculate the order (dc-1g3je): {error}"))?;
    let CoreRef::Array(sorted) = value.core_ref() else { return Err("Sort did not return an order (dc-1g3je)".into()) };
    let columns: Vec<u32> = (0..width as usize)
        .filter_map(|index| match sorted.get(0, index)?.core_ref() {
            CoreRef::Number(number) => Some(first + number as u32 - 1),
            _ => None,
        })
        .collect();
    if columns.iter().collect::<BTreeSet<_>>().len() != width as usize {
        return Err("Sort returned an unexpected order (dc-1g3je)".into());
    }
    Ok(columns)
}

//! Go To Special: the cells of a selection, or of the sheet, that are of one kind.
//!
//! A cell-kind search uses the sheet's used range when one cell is selected. A dependency
//! search starts at the selected cells. The answer is the areas to select.

use crate::{State, cell, grid_area, invalid, query::QueryWork, unavailable};
use calc_doc_model::CellInput;
use calc_host::value::{CellKey, CoreValue, GridArea};
use calc_host::{Axis, ProjectedValue};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::*;
use std::collections::BTreeSet;

const OWNER: &str = "dc-s2xup";
/// Excel's text when a Go To Special finds nothing.
const NONE: &str = "No cells were found.";
/// The most areas a selection is given.
const MOST_AREAS: usize = 8192;

fn none() -> Refusal {
    Refusal::Excel { reason: NONE.into() }
}

fn span(sheet: calc_host::value::SheetId, rows: (u32, u32), columns: (u32, u32)) -> Option<GridArea> {
    GridArea::new(CellKey::new(sheet, rows.0, columns.0).ok()?, CellKey::new(sheet, rows.1, columns.1).ok()?).ok()
}

/// Cells as the fewest rectangles of whole row runs: each row's runs, joined downwards where the
/// next row has the same run.
pub(crate) fn rectangles(sheet: calc_host::value::SheetId, cells: &BTreeSet<(u32, u32)>) -> Vec<GridArea> {
    // (first column, last column, first row, last row), open while the next row repeats the run.
    let mut open: Vec<(u32, u32, u32, u32)> = Vec::new();
    let mut done = Vec::new();
    let mut cells = cells.iter().copied().peekable();
    while let Some((row, first)) = cells.next() {
        let mut last = first;
        while cells.peek().is_some_and(|next| *next == (row, last + 1)) {
            last += 1;
            cells.next();
        }
        // Runs of rows before the previous one can no longer grow.
        open.retain(|run| {
            let grows = run.3 + 1 >= row;
            if !grows {
                done.push(*run);
            }
            grows
        });
        match open.iter_mut().find(|run| (run.0, run.1) == (first, last) && run.3 + 1 == row) {
            Some(run) => run.3 = row,
            None => open.push((first, last, row, row)),
        }
    }
    done.extend(open);
    done.sort_by_key(|run| (run.2, run.0));
    done.into_iter().filter_map(|(first, last, top, bottom)| span(sheet, (top, bottom), (first, last))).collect()
}

fn wanted(kinds: ValueKinds, value: &CoreValue) -> bool {
    match value {
        CoreValue::Number(_) => kinds.numbers,
        CoreValue::Text(_) => kinds.text,
        CoreValue::Logical(_) => kinds.logicals,
        CoreValue::Error(_) => kinds.errors,
        _ => false,
    }
}

fn overlap(a: GridArea, b: (u32, u32, u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let (top, left) = (a.first().row().max(b.0), a.first().column().max(b.1));
    let (bottom, right) = (a.last().row().min(b.2), a.last().column().min(b.3));
    (top <= bottom && left <= right).then_some((top, left, bottom, right))
}

fn bounds(area: GridArea) -> (u32, u32, u32, u32) {
    (area.first().row(), area.first().column(), area.last().row(), area.last().column())
}

/// Visible runs around ordered hidden indices within the bounds.
fn visible_bands(
    first: u32,
    last: u32,
    hidden: impl Iterator<Item = u32>,
    work: &mut impl FnMut(u64) -> Result<(), Refusal>,
) -> Result<Vec<(u32, u32)>, Refusal> {
    let mut bands = Vec::new();
    let mut start = first;
    for index in hidden {
        work(1)?;
        if start < index {
            bands.push((start, index - 1));
        }
        start = index + 1;
    }
    if start <= last {
        bands.push((start, last));
    }
    work(0)?;
    Ok(bands)
}

fn related_areas(
    state: &State,
    selected: &[GridArea],
    at: CellKey,
    direction: DependencyDirection,
    all_levels: bool,
    meter: &mut QueryWork,
) -> Result<Vec<GridArea>, Refusal> {
    let held = state.session(); let host = held.host();
    let scope = SourceRef::Cells {
        sheet: Sheet::of(at.sheet()),
        areas: match direction {
            DependencyDirection::Precedents => selected.iter().copied().map(Area::of).collect(),
            DependencyDirection::Dependents => vec![Area::of(GridArea::cell(at))],
        },
    };
    let graph = crate::dependencies::deps(
        state,
        &scope,
        direction,
        if all_levels { u16::MAX } else { 1 },
        DependencyGrouping::Reference,
        meter,
    )?;
    if !graph.unbound.is_empty() {
        return Err(unavailable(OWNER, "Dependency selection requires bound formulas"));
    }
    let visible = |area: GridArea| {
        host.model().sheet_by_id(area.sheet()).is_some_and(|sheet| {
            sheet.kind() == calc_doc_model::SheetKind::Worksheet
                && sheet.visibility() == calc_doc_model::SheetVisibility::Visible
        })
    };
    let mut related = Vec::new();
    for edge in graph.edges {
        match &graph.nodes[edge.to] {
            DependencyTarget::Source(SourceRef::Cells { areas, .. })
                if edge.kind != DependencyKind::Member
                    || matches!(&graph.nodes[edge.from], DependencyTarget::SheetSpan { .. }) =>
            {
                for area in areas {
                    let area = grid_area(*area)?;
                    if visible(area) {
                        related.push(area);
                    }
                }
            }
            DependencyTarget::SheetSpan { area, .. } if !all_levels => {
                let area = grid_area(*area)?;
                if visible(area) {
                    related.push(area);
                }
            }
            _ => {}
        }
    }
    let sheet = related.iter().find(|area| area.sheet() == at.sheet()).or_else(|| related.first())
        .ok_or_else(none)?.sheet();
    related.retain(|area| area.sheet() == sheet);
    if related.iter().all(|area| area.cell_count() == 1) {
        let mut order = std::collections::BTreeMap::new();
        for (index, area) in related.iter().enumerate() {
            order.entry((area.first().row(), area.first().column())).or_insert(index);
        }
        let mut areas = rectangles(sheet, &order.keys().copied().collect());
        // Excel joins neighbours and keeps separate areas in the order the formula reads them, so the
        // first one read becomes active.
        if direction == DependencyDirection::Precedents && !all_levels {
            areas.sort_by_cached_key(|area| {
                (area.first().row()..=area.last().row())
                    .flat_map(|row| (area.first().column()..=area.last().column()).map(move |column| (row, column)))
                    .map(|cell| order[&cell])
                    .min()
            });
        }
        return Ok(areas);
    }
    let mut result: Vec<GridArea> = Vec::new();
    for area in related {
        let mut added = vec![area];
        for prior in &result {
            meter.work(0, 0, added.len() as u64)?;
            added = added.into_iter().flat_map(|area| area.subtract(*prior)).collect();
            if added.is_empty() {
                break;
            }
        }
        result.extend(added);
        if result.len() > MOST_AREAS {
            return Err(Refusal::Excel { reason: "The selection is too large.".into() });
        }
    }
    Ok(result)
}

// Differences compare the entries, so a copied formula can agree even if
// its result changes. A live spill shares the formula at its anchor.
#[derive(PartialEq)]
enum Entry<'a> {
    Blank,
    Literal(&'a CellInput),
    Text(String),
    Formula(String, calc_doc_model::FormulaForm),
}

fn entry(host: &calc_host::HostState, key: CellKey, value: ProjectedValue) -> Result<Entry<'_>, Refusal> {
    let source = match value {
        ProjectedValue::Empty => return Ok(Entry::Blank),
        ProjectedValue::Literal(_) => key,
        ProjectedValue::Calculated { .. } => host.spill_owner(key).unwrap_or(key),
        _ => return Err(unavailable(OWNER, "Go To Special differences without current cells")),
    };
    match host.model().cell(source) {
        Some(CellInput::Formula(formula)) => host.formula_r1c1(source)
            .map(|code| Entry::Formula(code, formula.form()))
            .ok_or_else(|| unavailable(OWNER, "Go To Special differences with unsupported references")),
        Some(CellInput::Text(text)) => match String::from_utf16(text.text().utf16_code_units()) {
            Ok(text) => Ok(Entry::Text(text.chars().map(calc_host::value::unicode_simple_case_fold).collect())),
            Err(_) => Err(unavailable(OWNER, "Go To Special differences with unpaired surrogates")),
        },
        Some(input) => Ok(Entry::Literal(input)),
        None => Err(unavailable(OWNER, "Go To Special differences without an authored source")),
    }
}

pub(crate) fn find(
    state: &State,
    selected: &[Area],
    active: Key,
    kind: SpecialCells,
    budget: Budget,
    meter: &mut QueryWork,
) -> Result<SpecialCellsFound, Refusal> {
    let mut work = |cells| meter.work(cells, 0, 0);
    let held = state.session(); let host = held.host();
    let at = cell(active)?;
    let sheet = crate::query::checked_sheet(host, Sheet::of(at.sheet()))?;
    let selected = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
    if selected.is_empty() || selected.iter().any(|area| area.sheet() != sheet) {
        return Err(invalid("Select cells on one worksheet"));
    }
    let single = selected.len() == 1 && selected[0].first() == selected[0].last();
    let used = host.used_area(sheet);
    // One selected cell searches the used range; any other selection searches itself.
    let scope: Vec<GridArea> = if single { used.into_iter().collect() } else { selected.clone() };
    let found = |areas: Vec<GridArea>| -> Result<SpecialCellsFound, Refusal> {
        let first = areas.first().ok_or_else(none)?;
        if areas.len() > MOST_AREAS {
            return Err(Refusal::Excel { reason: "The selection is too large.".into() });
        }
        // The active cell stays where it is when the result holds it.
        let active = if areas.iter().any(|area| area.contains(at)) { at } else { first.first() };
        Ok(SpecialCellsFound {
            areas: areas.iter().copied().map(Area::of).collect(),
            active: Key::of(active),
        })
    };
    // Rules cover cells that hold nothing, so one selected cell searches the whole sheet for
    // them, not the used range.
    let within = |parts: &[(u32, u32, u32, u32)]| -> Vec<GridArea> {
        let mut areas = Vec::new();
        if single {
            for part in parts {
                if let Some(area) = span(sheet, (part.0, part.2), (part.1, part.3))
                    && !areas.contains(&area)
                {
                    areas.push(area);
                }
            }
            return areas;
        }
        for part in parts {
            for area in &scope {
                if let Some((top, left, bottom, right)) = overlap(*area, *part)
                    && let Some(area) = span(sheet, (top, bottom), (left, right))
                    && !areas.contains(&area)
                {
                    areas.push(area);
                }
            }
        }
        areas
    };
    match kind {
        SpecialCells::Constants(kinds) | SpecialCells::Formulas(kinds) => {
            let formulas = matches!(kind, SpecialCells::Formulas(_));
            let mut keys = Vec::new();
            for area in &scope {
                let Some(cells) = host.model().cells(*area) else { continue };
                for (key, input) in cells {
                    work(1)?;
                    if matches!(input, CellInput::Formula(_)) == formulas {
                        keys.push(key);
                    }
                }
            }
            // A constant is its entry; a formula is of the kind its current value has.
            let mut cells = BTreeSet::new();
            if formulas {
                let page = calc_host::project(host, &calc_host::ProjectionRequest { cells: keys.clone() })
                    .map_err(|error| Refusal::Excel { reason: format!("{error:?}") })?;
                for projected in page.cells() {
                    let value = match projected.value() {
                        ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => Some(value.clone()),
                        ProjectedValue::FileCached(cache) => Some(cache.value().to_value()),
                        _ => None,
                    };
                    let all = kinds.numbers && kinds.text && kinds.logicals && kinds.errors;
                    if value.as_ref().map_or(all, |value| wanted(kinds, value.core())) {
                        cells.insert((projected.at().row(), projected.at().column()));
                    }
                }
            } else {
                for key in keys {
                    let kept = match host.model().cell(key) {
                        Some(CellInput::Number(_)) => kinds.numbers,
                        Some(CellInput::Text(_)) => kinds.text,
                        Some(CellInput::Logical(_)) => kinds.logicals,
                        Some(CellInput::Error(_)) => kinds.errors,
                        _ => false,
                    };
                    if kept {
                        cells.insert((key.row(), key.column()));
                    }
                }
            }
            found(rectangles(sheet, &cells))
        }
        SpecialCells::Blanks | SpecialCells::RowDifferences | SpecialCells::ColumnDifferences => {
            let differences = !matches!(kind, SpecialCells::Blanks);
            if differences {
                if !selected.iter().any(|area| area.contains(at))
                    || host.merged_areas(sheet).iter().any(|merge| selected.iter().any(|area| merge.intersection(*area).is_some()))
                {
                    return Err(unavailable(OWNER, "Go To Special differences require an active cell in unmerged areas"));
                }
                // A single cell compares only with itself, unlike a cell-kind search.
                if single {
                    return Err(none());
                }
            }
            let mut cells = BTreeSet::new();
            for area in &scope {
                // Blanks stops at the used range. Differences includes empty
                // cells out to the edge of the selected rectangle.
                let (top, left, bottom, right) = if differences {
                    bounds(*area)
                } else {
                    let Some(part) = used.and_then(|used| overlap(*area, bounds(used))) else { continue };
                    part
                };
                let count = u64::from(bottom - top + 1) * u64::from(right - left + 1);
                if count > budget.cells.max(1) * 64 {
                    return Err(Refusal::OverBudget { counts: budget, alternatives: vec!["Select a smaller range".into()] });
                }
                // A second area may not contain the active column (row).
                // Append just the reference strip, never the gap between areas.
                let by_row = kind == SpecialCells::RowDifferences;
                let outside = differences && if by_row {
                    !(left..=right).contains(&at.column())
                } else {
                    !(top..=bottom).contains(&at.row())
                };
                let (width, height) = (right - left + 1, bottom - top + 1);
                let extra = if !outside { 0 } else if by_row { height } else { width };
                work(count + u64::from(extra))?;
                let key = |row, col| CellKey::new(sheet, row, col).expect("inside the worksheet");
                let mut request = calc_host::ProjectionRequest {
                    cells: (top..=bottom).flat_map(|row| (left..=right).map(move |col| key(row, col))).collect(),
                };
                if outside {
                    if by_row {
                        request.cells.extend((top..=bottom).map(|row| key(row, at.column())));
                    } else {
                        request.cells.extend((left..=right).map(|col| key(at.row(), col)));
                    }
                }
                let values = calc_host::project_values(host, &request)
                    .map_err(|error| Refusal::Excel { reason: format!("{error:?}") })?;
                if !differences {
                    cells.extend(request.cells.iter().zip(values).filter_map(|(key, value)| {
                        matches!(value, ProjectedValue::Empty).then_some((key.row(), key.column()))
                    }));
                    continue;
                }
                let entries = request.cells.iter().zip(values)
                    .map(|(&key, value)| entry(host, key, value)).collect::<Result<Vec<_>, _>>()?;
                for (index, key) in request.cells[..count as usize].iter().enumerate() {
                    let (row, col) = (key.row() - top, key.column() - left);
                    let reference = if outside {
                        count as usize + (if by_row { row } else { col }) as usize
                    } else if by_row {
                        (row * width + (at.column() - left)) as usize
                    } else {
                        ((at.row() - top) * width + col) as usize
                    };
                    if entries[index] != entries[reference] {
                        cells.insert((key.row(), key.column()));
                    }
                }
            }
            found(rectangles(sheet, &cells))
        }
        SpecialCells::CurrentRegion => found(vec![calc_host::current_region(host.model(), at)]),
        SpecialCells::CurrentRegionOrSheet => {
            let full = GridArea::full_sheet(sheet);
            if selected.as_slice() == [full] {
                return found(vec![full]);
            }
            let expanded = if let Some(table) = host.model().definitions().tables().iter()
                .find(|table| table.area.contains(at))
            {
                let (first, last) = (table.area.first(), table.area.last());
                let top = first.row().saturating_add(table.header_rows);
                let bottom = last.row().saturating_sub(table.totals_rows);
                let data = (top <= bottom).then(|| span(sheet, (top, bottom), (first.column(), last.column()))).flatten();
                if selected.as_slice() == [table.area] {
                    full
                } else if let Some(data) = data.filter(|data| selected.as_slice() != [*data]) {
                    data
                } else {
                    table.area
                }
            } else {
                let region = calc_host::current_region(host.model(), at);
                if selected.as_slice() == [region] { full } else { region }
            };
            found(vec![expanded])
        }
        SpecialCells::CurrentArray => {
            let array = host.model().array_containing(at).map(|array| array.area());
            let spill = || {
                let anchor = host.spill_owner(at).unwrap_or(at);
                let page = calc_host::project(host, &calc_host::ProjectionRequest { cells: vec![anchor] }).ok()?;
                match page.cells().first()?.spill()? {
                    calc_host::ProjectedSpill::Filled(area) => Some(area),
                    calc_host::ProjectedSpill::Blocked(_) => None,
                }
            };
            found(array.or_else(spill).into_iter().collect())
        }
        SpecialCells::LastCell => {
            let last = used.ok_or_else(none)?.last();
            // Copying whole rows or columns as text asks where the cells end, hidden ones included.
            let last = if single { host.used_end(sheet).unwrap_or(last) } else { last };
            found(vec![GridArea::cell(last)])
        }
        SpecialCells::VisibleCellsOnly => {
            let definitions = host.model().definitions();
            let layout = definitions.visible_axis_layouts();
            let hidden_columns: Vec<_> = layout.bands(sheet, Axis::Columns)
                .filter_map(|(column, format)| format.hidden().then_some(column))
                .collect();
            let mut areas = Vec::new();
            for area in &selected {
                let (top, left, bottom, right) = bounds(*area);
                let rows = if layout.rows_hidden_by_default(sheet) {
                    let mut rows: Vec<(u32, u32)> = Vec::new();
                    let listed = layout.bands(sheet, Axis::Rows).filter(|(row, format)| (top..=bottom).contains(row) && !format.hidden());
                    for (row, _) in listed {
                        work(1)?;
                        match rows.last_mut() {
                            Some((_, last)) if *last + 1 == row => *last = row,
                            _ => rows.push((row, row)),
                        }
                    }
                    rows
                } else {
                    let hidden_rows = definitions.hidden_rows(sheet, top, bottom).map(|(row, _)| row);
                    visible_bands(top, bottom, hidden_rows, &mut work)?
                };
                let first_hidden = hidden_columns.partition_point(|&column| column < left);
                let after_hidden = hidden_columns.partition_point(|&column| column <= right);
                let hidden = hidden_columns[first_hidden..after_hidden].iter().copied();
                let columns = visible_bands(left, right, hidden, &mut work)?;
                for (first_row, last_row) in &rows {
                    for (first_column, last_column) in &columns {
                        areas.extend(span(sheet, (*first_row, *last_row), (*first_column, *last_column)));
                        if areas.len() > MOST_AREAS {
                            return Err(Refusal::Excel { reason: "The selection is too large.".into() });
                        }
                    }
                }
            }
            found(areas)
        }
        SpecialCells::Notes => {
            let cells: BTreeSet<(u32, u32)> = host
                .model()
                .definitions()
                .review_notes(sheet)
                .iter()
                .filter(|note| single || scope.iter().any(|area| area.contains(note.at)))
                .map(|note| (note.at.row(), note.at.column()))
                .collect();
            found(rectangles(sheet, &cells))
        }
        SpecialCells::ConditionalFormats { same } => {
            let rules = host.model().definitions().conditional_rules(sheet);
            let parts: Vec<_> = rules
                .iter()
                .filter(|rule| !same || rule.areas.iter().any(|area| area.contains(at)))
                .flat_map(|rule| rule.areas.iter().copied().map(bounds))
                .collect();
            found(if same { parts.iter().filter_map(|part| span(sheet, (part.0, part.2), (part.1, part.3))).collect() } else { within(&parts) })
        }
        SpecialCells::DataValidation { same: false } => {
            found(calc_host::validation_areas(host.model(), &selected))
        }
        SpecialCells::DataValidation { same: true } => {
            let holds = |part: &(u32, u32, u32, u32)| {
                (part.0..=part.2).contains(&at.row()) && (part.1..=part.3).contains(&at.column())
            };
            let rules = host.model().definitions().validations(sheet);
            let parts: Vec<_> = rules
                .iter()
                .filter(|rule| rule.areas.iter().any(holds))
                .flat_map(|rule| rule.areas.iter().copied())
                .collect();
            found(parts.iter().filter_map(|part| span(sheet, (part.0, part.2), (part.1, part.3))).collect())
        }
        SpecialCells::Objects => Err(unavailable(OWNER, "Go To Special: Objects")),
        SpecialCells::Precedents { all_levels } => found(related_areas(
            state, &selected, at, DependencyDirection::Precedents, all_levels, meter,
        )?),
        SpecialCells::Dependents { all_levels } => found(related_areas(
            state, &selected, at, DependencyDirection::Dependents, all_levels, meter,
        )?),
    }
}

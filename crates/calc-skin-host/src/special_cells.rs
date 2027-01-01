//! Go To Special: the cells of a selection, or of the sheet, that are of one kind.
//!
//! A cell-kind search uses the sheet's used range when one cell is selected. A dependency
//! search starts at the selected cells. The answer is the areas to select.

use crate::{State, cell, grid_area, invalid, query::QueryWork, unavailable};
use calc_host::value::{CellKey, GridArea};
use calc_host::{SpecialKind, SpecialLimits, SpecialRefusal, rectangles};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::*;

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
        areas: selected.iter().copied().map(Area::of).collect(),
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
                    let filled = (direction == DependencyDirection::Dependents && area.cell_count() == 1)
                        .then(|| host.spill_area(area.first())).flatten();
                    let area = filled.unwrap_or(area);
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
    let cells: u64 = related.iter().map(|area| area.cell_count()).sum();
    if cells == related.len() as u64 || direction == DependencyDirection::Dependents && cells <= 100_000 {
        let mut order = std::collections::BTreeMap::new();
        for (index, area) in related.iter().enumerate() {
            meter.work(0, 0, area.cell_count())?;
            for row in area.first().row()..=area.last().row() {
                for column in area.first().column()..=area.last().column() {
                    order.entry((row, column)).or_insert(index);
                }
            }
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

pub(crate) fn find(
    state: &State,
    selected: &[Area],
    active: Key,
    kind: SpecialCells,
    budget: Budget,
    meter: &mut QueryWork,
) -> Result<SpecialCellsFound, Refusal> {
    let held = state.session(); let host = held.host();
    let at = cell(active)?;
    let sheet = crate::query::checked_sheet(host, Sheet::of(at.sheet()))?;
    let selected = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
    if selected.is_empty() || selected.iter().any(|area| area.sheet() != sheet) {
        return Err(invalid("Select cells on one worksheet"));
    }
    let single = selected.len() == 1 && selected[0].first() == selected[0].last();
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
    let kinds = |kinds: ValueKinds| calc_host::ValueKinds {
        numbers: kinds.numbers,
        text: kinds.text,
        logicals: kinds.logicals,
        errors: kinds.errors,
    };
    let of_kind = |kind: SpecialKind, meter: &mut QueryWork| {
        let limits = SpecialLimits {
            areas: MOST_AREAS,
            cells: budget.cells.max(1) * 64,
            meter: &mut |cells| meter.work(cells, 0, 0),
        };
        calc_host::special_cells(host, &selected, at, kind, limits).map_err(|why| match why {
            SpecialRefusal::None => none(),
            SpecialRefusal::TooMany => Refusal::Excel { reason: "The selection is too large.".into() },
            SpecialRefusal::TooLarge => Refusal::OverBudget { counts: budget, alternatives: vec!["Select a smaller range".into()] },
            SpecialRefusal::Unavailable(what) => unavailable(OWNER, what),
            SpecialRefusal::Failed(reason) => Refusal::Excel { reason },
            SpecialRefusal::Stopped(refusal) => refusal,
        })
    };
    match kind {
        SpecialCells::Constants(values) => found(of_kind(SpecialKind::Constants(kinds(values)), meter)?),
        SpecialCells::Formulas(values) => found(of_kind(SpecialKind::Formulas(kinds(values)), meter)?),
        SpecialCells::Blanks => found(of_kind(SpecialKind::Blanks, meter)?),
        SpecialCells::RowDifferences => found(of_kind(SpecialKind::RowDifferences, meter)?),
        SpecialCells::ColumnDifferences => found(of_kind(SpecialKind::ColumnDifferences, meter)?),
        SpecialCells::VisibleCellsOnly => found(of_kind(SpecialKind::Visible, meter)?),
        SpecialCells::Notes => found(of_kind(SpecialKind::Notes, meter)?),
        SpecialCells::ConditionalFormats { same } => found(of_kind(SpecialKind::ConditionalFormats { same }, meter)?),
        SpecialCells::DataValidation { same } => found(of_kind(SpecialKind::DataValidation { same }, meter)?),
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
        SpecialCells::CurrentArray => found(calc_host::current_array(host, at).into_iter().collect()),
        SpecialCells::LastCell => {
            let last = host.used_area(sheet).ok_or_else(none)?.last();
            // Copying whole rows or columns as text asks where the cells end, hidden ones included.
            let last = if single { host.used_end(sheet).unwrap_or(last) } else { last };
            found(vec![GridArea::cell(last)])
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


//! AutoFilter commands use detached CalcFml criteria evaluation over worksheet values.
use crate::value::{CellKey, CoreRef, GridArea, MAX_COLUMNS, MAX_ROWS, SheetId};
use crate::{CellEdit, HostState, ProjectedValue, ProjectionRequest};
pub use calc_doc_model::{AutoFilter, FilterCriteria, FilterOperator, FilterPredicate};
use calc_doc_model::SortedLook;
pub use calc_object_model::command_bars::SelectedCellFilter;
use calc_engine::{DetachedEvaluationContext, DetachedReadPolicy};
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

mod menu;
pub use menu::{
    ColumnColor, ColumnContent, ColumnIcon, FilterMenu, FilterValue, filter_menu, filter_operand, prepare_filter_criteria,
    shown_filter_operand,
};

/// The block of non-empty cells around `at`, grown through every neighbouring non-empty cell (Excel's CurrentRegion). The
/// cells that arrays, data tables and spilled results fill count as any other.
pub fn current_region(host: &HostState, at: CellKey) -> GridArea {
    region(host, GridArea::cell(at))
}

fn region(host: &HostState, area: GridArea) -> GridArea {
    region_around(area, |key| has_content(host, key))
}

/// Whether the cell `at` holds something: an entry of its own, or a value that a formula elsewhere puts there.
pub(crate) fn has_content(host: &HostState, at: CellKey) -> bool {
    let definitions = host.model().definitions();
    host.model().cell(at).is_some()
        || definitions.arrays_meeting(GridArea::cell(at)).any(|array| {
            array.kind() == calc_doc_model::ArrayKind::Legacy || host.engine.cached_array(array.anchor()).is_some()
        })
        || definitions.data_table_containing(at).is_some()
        || host.spill_owner(at).is_some()
}

/// `area` of a worksheet's filter with the rows right below it, as far down as the block of cells around it reaches:
/// setting a condition and Reapply take those in (Excel 16.0.20729, engine cases ms-fillrows-remote-*).
pub(crate) fn with_rows_below(host: &HostState, area: GridArea) -> GridArea {
    let last = region(host, area).last().row().max(area.last().row());
    let end = CellKey::new(area.sheet(), last, area.last().column()).expect("inside the grid");
    let longer = GridArea::new(area.first(), end).expect("an ordered area");
    let mut tables = host.model().definitions().tables().iter();
    if tables.any(|table| table.area.intersection(longer).is_some()) { area } else { longer }
}

/// The range that a condition set now decides about: what a filter's menu offers comes from there.
fn reached(host: &HostState, area: GridArea, table: Option<&str>) -> GridArea {
    if table.is_none() { with_rows_below(host, area) } else { area }
}

fn region_around(area: GridArea, filled: impl Fn(CellKey) -> bool) -> GridArea {
    let sheet = area.sheet();
    let occupied = |row: u32, column: u32| CellKey::new(sheet, row, column).is_ok_and(&filled);
    let (mut top, mut left, mut bottom, mut right) = (area.first().row(), area.first().column(), area.last().row(), area.last().column());
    // For each side the line of cells last found empty, so that a long list reads each cell beside it once.
    let mut empty = [(0, 0, 0); 4];
    let mut has = |side: usize, line: u32, from: u32, to: u32, filled: &dyn Fn(u32) -> bool| {
        let (known, first, last) = empty[side];
        let found = if known == line {
            (from..first).chain(last + 1..=to).any(filled)
        } else {
            (from..=to).any(filled)
        };
        if !found {
            empty[side] = (line, from, to);
        }
        found
    };
    loop {
        let (t, l, b, r) = (
            top.saturating_sub(1).max(1),
            left.saturating_sub(1).max(1),
            (bottom + 1).min(MAX_ROWS),
            (right + 1).min(MAX_COLUMNS),
        );
        let mut grown = (top, left, bottom, right);
        if t < top && has(0, t, l, r, &|column| occupied(t, column)) {
            grown.0 = t;
        }
        if b > bottom && has(1, b, l, r, &|column| occupied(b, column)) {
            grown.2 = b;
        }
        if l < left && has(2, l, t, b, &|row| occupied(row, l)) {
            grown.1 = l;
        }
        if r > right && has(3, r, t, b, &|row| occupied(row, r)) {
            grown.3 = r;
        }
        if grown == (top, left, bottom, right) {
            break;
        }
        (top, left, bottom, right) = grown;
    }
    let corner = |row, column| CellKey::new(sheet, row, column).expect("inside the grid");
    GridArea::new(corner(top, left), corner(bottom, right)).expect("an ordered area")
}

/// Prepares the worksheet or table AutoFilter toggle for a selection.
pub fn prepare_filter_toggle(
    host: &HostState,
    selected: GridArea,
) -> Result<Vec<CellEdit>, String> {
    let sheet = selected.sheet();
    if host.model().sheet_by_id(sheet).is_none() {
        return Err("The worksheet is unavailable".into());
    }
    let definitions = host.model().definitions();
    let revision = host.revision().get();
    if let Some(table) = definitions
        .tables()
        .iter()
        .find(|table| table.area.intersection(selected) == Some(selected))
    {
        let change = if table.filter.is_some() {
            FilterChange::Remove
        } else {
            let area = table_filter_area(table).ok_or("The table must have a header and data rows")?;
            FilterChange::Enable { area }
        };
        return prepare_for(host, sheet, revision, Some(&table.part), change);
    }
    let change = if definitions.auto_filter(sheet).is_some() {
        FilterChange::Remove
    } else {
        let area = if selected.cell_count() == 1 {
            current_region(host, selected.first())
        } else {
            selected
        };
        FilterChange::Enable { area }
    };
    prepare(host, sheet, revision, change)
}

pub(crate) fn table_filter_area(table: &calc_doc_model::Table) -> Option<GridArea> {
    let end = table.area.last();
    let last_data_row = end
        .row()
        .checked_sub(table.totals_rows)
        .filter(|&row| row > table.area.first().row() && table.header_rows > 0)?;
    let last = CellKey::new(table.sheet, last_data_row, end.column()).ok()?;
    GridArea::new(table.area.first(), last).ok()
}

/// Prepare one Cell > Filter command. Resolve the criterion and the range from the
/// same workbook revision. Never replace a different list on the worksheet.
pub fn prepare_filter_by_cell(
    host: &HostState,
    at: CellKey,
    by: SelectedCellFilter,
) -> Result<Vec<CellEdit>, String> {
    let (area, table) = selected_filter(host, at)?;
    let change = match by {
        SelectedCellFilter::Value => {
            let page = crate::project(host, &ProjectionRequest { cells: vec![at] })
                .map_err(|e| e.to_string())?;
            let value = page.cells()[0].value();
            // A date is kept by its text too, so only the cells that show it stay (Excel, dc-2y7n7).
            let text = filter_value_text(host, at, value)?;
            let blank = text.is_empty();
            let criteria = FilterCriteria::Values { values: if blank { Vec::new() } else { vec![text] }, blank };
            FilterChange::EnableColumn { area, column: at.column(), criteria: Some(criteria) }
        }
        SelectedCellFilter::Fill | SelectedCellFilter::Font => FilterChange::SelectedColor {
            area,
            at,
            cell_color: by == SelectedCellFilter::Fill,
        },
    };
    prepare_for(host, at.sheet(), host.revision().get(), table, change)
}

/// Keep the rows whose cell shows the same conditional format icon as `at`, or no icon when `at` has none.
pub fn prepare_filter_by_icon(host: &HostState, at: CellKey) -> Result<Vec<CellEdit>, String> {
    let (area, table) = selected_filter(host, at)?;
    let criteria = match cell_marks(host, at.sheet(), &[at], MarkKind::Icon)?.remove(0) {
        CellMark::Icon(Some((set, index))) => FilterCriteria::Icon { set, index: Some(index as u32) },
        // The file needs the name of a set here too; which one does not matter.
        _ => FilterCriteria::Icon { set: "3Arrows".into(), index: None },
    };
    let change = FilterChange::EnableColumn {
        area,
        column: at.column(),
        criteria: Some(criteria),
    };
    prepare_for(host, at.sheet(), host.revision().get(), table, change)
}

/// The filter's range around a cell of its data rows, and the table it belongs to.
fn selected_filter(host: &HostState, at: CellKey) -> Result<(GridArea, Option<&str>), String> {
    let sheet = at.sheet();
    let definitions = host.model().definitions();
    let table = definitions.tables().iter().find(|table| table.area.contains(at));
    let area = match table {
        Some(table) => table.filter.as_ref().map(|filter| filter.area)
            .or_else(|| table_filter_area(table))
            .ok_or("The table must have a header and data rows")?,
        // The menu offers the colors of the rows right below too, and these come in with the condition.
        None => match definitions.auto_filter(sheet).map(|filter| filter.area) {
            Some(own) if own.contains(at) => own,
            Some(own) => with_rows_below(host, own),
            None => current_region(host, at),
        },
    };
    if !area.contains(at) || at.row() == area.first().row() {
        return Err(refusal("needs a selected cell inside the filter's data rows"));
    }
    Ok((area, table.map(|t| t.part.as_str())))
}

/// What a sort or filter compares instead of a cell's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// The fill color, a conditional one included.
    Fill,
    /// The font color, a conditional one included.
    Font,
    /// The conditional format's icon.
    Icon,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CellMark {
    Color(Option<String>),
    Icon(Option<(String, usize)>),
}

/// The color or icon each of `cells` shows, from current values.
pub(crate) fn cell_marks(
    host: &HostState,
    sheet: SheetId,
    cells: &[CellKey],
    kind: MarkKind,
) -> Result<Vec<CellMark>, String> {
    let context = DetachedEvaluationContext::new_with_numeric_mode(
        &host.engine,
        host.model(),
        DetachedReadPolicy::CurrentValues,
        &host.options.numeric,
    )
    .map_err(refusal)?;
    let definitions = host.model().definitions();
    for rule in definitions.conditional_rules(sheet) {
        if cells
            .iter()
            .any(|at| rule.areas.iter().any(|area| area.contains(*at)))
            && (context.all_formula_values_current() != Some(true)
                || calc_doc::conditional_rule(rule).map_or(true, |parsed| {
                    parsed.unread && parsed.extension_id.is_none()
                }))
        {
            return Err(refusal(
                "needs current values and conditional formats this version reads",
            ));
        }
    }
    // The colors of a table's style do not count as a cell's own (Excel 16.0.20625, dc-q4i5y).
    let bounds = cells
        .iter()
        .try_fold(None, |bounds: Option<GridArea>, &at| {
            let Some(bounds) = bounds else {
                return Some(Some(GridArea::cell(at)));
            };
            let (first, last) = (bounds.first(), bounds.last());
            let corner = |row, column| CellKey::new(sheet, row, column).ok();
            let area = GridArea::new(
                corner(first.row().min(at.row()), first.column().min(at.column()))?,
                corner(last.row().max(at.row()), last.column().max(at.column()))?,
            )
            .ok()?;
            Some(Some(area))
        })
        .flatten()
        .ok_or_else(|| refusal("needs cells on one worksheet"))?;
    let formats = host.conditional_formats_for(bounds, &context);
    cells
        .iter()
        .map(|&at| match kind {
            MarkKind::Fill | MarkKind::Font => {
                effective_filter_color(host, at, kind == MarkKind::Fill, &formats, &context)
                    .map(CellMark::Color)
            }
            MarkKind::Icon => shown_icon(host, at, &formats, &context).map(CellMark::Icon),
        })
        .collect()
}

fn shown_icon(
    host: &HostState,
    at: CellKey,
    formats: &crate::ConditionalFormats,
    context: &DetachedEvaluationContext<'_>,
) -> Result<Option<(String, usize)>, String> {
    let refused = formats.refused();
    let icon = formats
        .look_in(host, at, context)
        .and_then(|look| look.icon)
        .filter(crate::conditional::IconLook::is_drawn);
    if formats.refused() != refused {
        return Err(refusal(
            "the conditional-format formula or its current inputs are unavailable",
        ));
    }
    Ok(icon.map(|icon| (icon.set, icon.index)))
}

/// Whether the cell's number format shows a date or time.
fn dated(host: &HostState, at: CellKey) -> bool {
    crate::copy::date_format(host.number_format(at).unwrap_or(""))
}

/// Cell > Filter and the header drop-down use the same choices.
fn filter_value_text(host: &HostState, at: CellKey, value: &ProjectedValue) -> Result<String, String> {
    let value = match value {
        ProjectedValue::Empty => return Ok(String::new()),
        value => value.shown()
            .ok_or_else(|| refusal("needs calculated values; calculate the range before opening its list"))?,
    };
    criterion_text(host, at, &value)
}

/// The text a list of values names a cell by: the shown text, whatever the column's width. Excel saves that text and
/// matches on it letter by letter: 1234.5 shown as 1,234.50 is not found as 1234.5, nor where the thousands are parted by
/// a space, and a third is 0.333333333 (Excel 16.0.20625, dc-2y7n7).
fn criterion_text(host: &HostState, at: CellKey, value: &crate::value::CalcValue) -> Result<String, String> {
    Ok(match value.core_ref() {
        CoreRef::Text(t) => t.to_string_lossy(),
        CoreRef::Number(n) => {
            crate::automation::WorkbookAutomation::value_in_width(host, value, at, None).ok()
                // Without the padding of an accounting format.
                .map(|shown| shown.trim().to_owned())
                // A number that its format does not show at all is named by its plain number.
                .filter(|shown| !shown.is_empty())
                .unwrap_or_else(|| n.to_string())
        }
        CoreRef::Logical(b) => if b { "TRUE" } else { "FALSE" }.into(),
        CoreRef::Error(e) => e.excel_spelling().into(),
        CoreRef::Empty => String::new(),
        _ => return Err(refusal("cannot list a non-scalar value")),
    })
}

/// Prepares Reapply for the table that holds `at`, or else for the worksheet's AutoFilter. The rows that stay visible
/// are sorted once more, as the list was sorted last.
pub fn prepare_filter_reapply(host: &HostState, at: CellKey) -> Result<Vec<CellEdit>, String> {
    prepare_filter_reapply_from(host, at).map(|(edits, _)| edits)
}

/// The filter's half of [`prepare_filter_reapply`]: the rows keep their order.
pub(crate) fn prepare_filter_only(host: &HostState, at: CellKey) -> Result<Vec<CellEdit>, String> {
    prepare_filter_at(host, at, FilterChange::Reapply, "reapply")
}

/// [`prepare_filter_reapply`], and where the formulas of the rows it sorts come from.
pub fn prepare_filter_reapply_from(host: &HostState, at: CellKey) -> Result<(Vec<CellEdit>, Option<crate::ShownFrom>), String> {
    let mut edits = prepare_filter_only(host, at)?;
    let definitions = host.model().definitions();
    let table = definitions.tables().iter().find(|table| table.filter.is_some() && table.area.contains(at));
    let sorted = match table {
        Some(table) => {
            let after = edits.iter().find_map(|edit| match edit {
                CellEdit::Tables(tables) => tables.iter().find(|own| own.part == table.part)?.filter.as_ref(),
                _ => None,
            });
            match after.or(table.filter.as_ref()) {
                Some(filter) => crate::actions::prepare_sort_again(host, table, &filter.filtered_rows)?,
                None => None,
            }
        }
        None => {
            let after = edits.iter().find_map(|edit| match edit {
                CellEdit::AutoFilter { filter, .. } => filter.as_ref(),
                _ => None,
            });
            match after.or(definitions.auto_filter(at.sheet())) {
                Some(filter) => crate::actions::prepare_list_sort_again(host, filter)?,
                None => None,
            }
        }
    };
    let Some((mut sorted, from)) = sorted else { return Ok((edits, None)) };
    // The sort leaves the definitions as they are, but for a sort they remember, which stays the same here.
    sorted.retain(|edit| !matches!(edit, CellEdit::Tables(_) | CellEdit::AutoFilter { .. }));
    edits.extend(sorted);
    Ok((edits, Some(from)))
}

/// Prepares Clear for the table that holds `at`, or else for the worksheet's AutoFilter: the criteria go, the
/// filter stays. The sort that it remembers goes too, and the rows keep their order; `ShowAllData` keeps the sort
/// (Excel 16.0.20729).
pub fn prepare_filter_clear(host: &HostState, at: CellKey) -> Result<Vec<CellEdit>, String> {
    let mut edits = prepare_filter_at(host, at, FilterChange::Clear, "clear")?;
    let definitions = host.model().definitions();
    if let Some(table) = definitions.tables().iter().find(|table| table.filter.is_some() && table.area.contains(at)) {
        if !table.sorted.is_empty() {
            if !edits.iter().any(|edit| matches!(edit, CellEdit::Tables(_))) {
                edits.push(CellEdit::Tables(definitions.tables().to_vec()));
            }
            for edit in &mut edits {
                if let CellEdit::Tables(tables) = edit {
                    tables.iter_mut().filter(|own| own.part == table.part).for_each(|own| own.sorted.clear());
                }
            }
        }
    } else if let Some(filter) = definitions.auto_filter(at.sheet()).filter(|filter| !filter.sorted.is_empty()) {
        if !edits.iter().any(|edit| matches!(edit, CellEdit::AutoFilter { .. })) {
            edits.push(CellEdit::AutoFilter { sheet: at.sheet(), filter: Some(filter.clone()) });
        }
        for edit in &mut edits {
            if let CellEdit::AutoFilter { filter: Some(next), .. } = edit {
                next.sorted.clear();
            }
        }
    }
    Ok(edits)
}

fn prepare_filter_at(host: &HostState, at: CellKey, change: FilterChange, verb: &str) -> Result<Vec<CellEdit>, String> {
    let sheet = at.sheet();
    if host.model().sheet_by_id(sheet).is_none() {
        return Err("The worksheet is unavailable".into());
    }
    let definitions = host.model().definitions();
    let revision = host.revision().get();
    if let Some(table) = definitions
        .tables()
        .iter()
        .find(|table| table.filter.is_some() && table.area.contains(at))
    {
        return prepare_for(host, sheet, revision, Some(&table.part), change);
    }
    if definitions.auto_filter(sheet).is_none() {
        return Err(format!("There is no filter on this worksheet to {verb}"));
    }
    prepare(host, sheet, revision, change)
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Change the range, criteria, or visibility of an AutoFilter.
pub enum FilterChange {
    /// Filter by a cell's fill or font color.
    Color {
        /// One-based worksheet column.
        column: u32,
        /// Match the fill when true or the font when false.
        cell_color: bool,
        /// Color text to resolve into a differential format.
        color: String,
    },
    /// Filter one column by a fill or font color as `Range.AutoFilter` does, first enabling the filter over `area` when
    /// there is none.
    EnableColor {
        /// Range containing the header row and the data rows, used only when no filter exists.
        area: GridArea,
        /// One-based worksheet column.
        column: u32,
        /// Match the fill when true or the font when false.
        cell_color: bool,
        /// The color; empty for no fill, or for the automatic font color.
        color: String,
    },
    /// Filter the chosen range using a cell's effective fill or font colour.
    SelectedColor {
        /// Range to use when enabling AutoFilter.
        area: GridArea,
        /// Cell whose colour supplies the criterion.
        at: CellKey,
        /// Match the fill when true and the font when false.
        cell_color: bool,
    },
    /// Set the AutoFilter range.
    Enable {
        /// Range containing the header row and the data rows.
        area: GridArea,
    },
    /// Change the criterion for one column.
    Column {
        /// One-based worksheet column.
        column: u32,
        /// New criterion, or `None` to clear the column's criterion.
        criteria: Option<FilterCriteria>,
    },
    /// Set one column's criterion from displayed values as `Range.AutoFilter Field, Criteria`
    /// does, first enabling the filter over `area` when the sheet has none.
    EnableColumn {
        /// Range containing the header row and the data rows, used only when no filter exists.
        area: GridArea,
        /// One-based worksheet column.
        column: u32,
        /// New criterion, or `None` to clear the column's criterion.
        criteria: Option<FilterCriteria>,
    },
    /// Another change, which also shows or hides the arrow of one column, as `VisibleDropDown` asks.
    WithButton {
        /// One-based worksheet column.
        column: u32,
        /// Whether the header keeps its arrow.
        shown: bool,
        /// The change itself.
        change: Box<FilterChange>,
    },
    /// Clear all criteria while retaining the filter range.
    Clear,
    /// Remove the filter.
    Remove,
    /// Apply the existing criteria again to current cell values.
    Reapply,
}
fn refusal(detail: impl std::fmt::Display) -> String {
    format!("AutoFilter {detail} (dc-971p); nothing changed")
}
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}
fn label(at: CellKey) -> String {
    let mut col = at.column();
    let mut chars = Vec::new();
    while col > 0 {
        chars.push(char::from(b'A' + ((col - 1) % 26) as u8));
        col = (col - 1) / 26;
    }
    format!(
        "{}{}",
        chars.into_iter().rev().collect::<String>(),
        at.row()
    )
}
/// Whether protection refuses a person's filter command on `sheet`. `toggle` is Data > Filter; the other commands choose
/// what a filter shows, and Filter by Selected Cell's Value also switches one on where there is none (Excel 16.0.20625,
/// docs/research/protection-2026-12-22).
pub fn filter_protected(host: &HostState, sheet: SheetId, toggle: bool) -> bool {
    host.protection_refuses(sheet, filter_edit(toggle)).unwrap_or(true)
}

/// What protection is asked about a change to a filter.
fn filter_edit(toggle: bool) -> crate::ProtectedEdit<'static> {
    if toggle { crate::ProtectedEdit::Checked } else { crate::ProtectedEdit::Filter }
}

fn validate_editable_sheet(host: &HostState, sheet: SheetId, edit: crate::ProtectedEdit<'_>) -> Result<(), String> {
    if host.model().sheet_by_id(sheet).is_none()
        || host.loaded().sheet(sheet).is_some_and(|loaded| loaded.is_macro_sheet())
        // A program's filter edit has met the object model's AutoFilter rules (AllowFiltering, UserInterfaceOnly).
        || host
            .protection_refuses(sheet, edit)
            .unwrap_or(true)
    {
        return Err(refusal("requires an editable worksheet"));
    }
    Ok(())
}

/// Whether the table's own filter chooses rows.
fn hides_rows(table: &calc_doc_model::Table) -> bool {
    table.filter.as_ref().is_some_and(|filter| !filter.columns.is_empty() || !filter.filtered_rows.is_empty())
}

/// Whether a filter of `sheet`, its own or a table's, has chosen rows. One that takes every row counts too.
pub(crate) fn chooses_rows(host: &HostState, sheet: SheetId) -> bool {
    let definitions = host.model().definitions();
    let own = definitions.auto_filters().any(|(of, filter)| of == sheet && (!filter.columns.is_empty() || !filter.filtered_rows.is_empty()));
    own || definitions.tables().iter().any(|table| table.sheet == sheet && hides_rows(table))
}

/// A filter that begins over `area`: of a header merged across columns only the first has an arrow, and a merged cell
/// has its value in its first row alone, the others count as blank.
fn begin(host: &HostState, area: GridArea) -> AutoFilter {
    let mut filter = AutoFilter::new(area);
    let header = area.first().row();
    for merged in host.merged_areas(area.sheet()) {
        if (merged.first().row()..=merged.last().row()).contains(&header) {
            filter.merged_buttons.extend((merged.first().column() + 1..=merged.last().column())
                .filter(|column| (area.first().column()..=area.last().column()).contains(column)));
        }
    }
    filter
}

pub(crate) fn prepare(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    change: FilterChange,
) -> Result<Vec<CellEdit>, String> {
    prepare_for(host, sheet, revision, None, change)
}
pub(crate) fn prepare_for(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    table: Option<&str>,
    change: FilterChange,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err("The workbook changed; reopen the filter and try again".into());
    }
    let (change, button) = match change {
        FilterChange::WithButton { column, shown, change } => (*change, Some((column, shown))),
        change => (change, None),
    };
    let (change, seed_area) = match change {
        FilterChange::SelectedColor { area, at, cell_color } => {
            if area.sheet() != sheet || !area.contains(at) || at.row() == area.first().row() {
                return Err(refusal("needs a selected cell inside the filter's data rows"));
            }
            let context = DetachedEvaluationContext::new_with_numeric_mode(
                &host.engine, host.model(), DetachedReadPolicy::CurrentValues, &host.options.numeric,
            ).map_err(refusal)?;
            let formats = host.conditional_formats_for(GridArea::cell(at), &context);
            let color = effective_filter_color(host, at, cell_color, &formats, &context)?;
            (FilterChange::Color { column: at.column(), cell_color, color: color.unwrap_or_default() }, Some(area))
        }
        FilterChange::EnableColor { area, column, cell_color, color } => (FilterChange::Color { column, cell_color, color }, Some(area)),
        change => (change, None),
    };
    let mut staged_styles = None;
    let change = match change {
        FilterChange::Color {
            column,
            cell_color,
            color,
        } => {
            let mut styles = (**host.styles()).clone();
            let dxf_id = color_format(&mut styles, cell_color, &color)?;
            staged_styles = Some(styles);
            let criteria = Some(FilterCriteria::Color { dxf_id, cell_color });
            match seed_area {
                Some(area) => FilterChange::EnableColumn { area, column, criteria },
                None => FilterChange::Column { column, criteria },
            }
        }
        change => change,
    };
    let target = if let Some(part) = table {
        Some(
            host.model()
                .definitions()
                .tables()
                .iter()
                .find(|t| t.part == part && t.sheet == sheet)
                .ok_or("The table no longer exists")?,
        )
    } else {
        None
    };
    let old = target.map_or_else(
        || host.model().definitions().auto_filter(sheet),
        |t| t.filter.as_ref(),
    );
    let edit = filter_edit(matches!(change, FilterChange::Enable { .. } | FilterChange::Remove));
    let mut seed = None;
    let change = match change {
        FilterChange::EnableColumn {
            area,
            column,
            criteria,
        } => {
            if old.is_none() {
                if area.sheet() != sheet {
                    return Err(refusal("range belongs to another worksheet"));
                }
                validate_editable_sheet(host, area.sheet(), edit)?;
                seed = Some(begin(host, area));
            }
            FilterChange::Column { column, criteria }
        }
        change => change,
    };
    let next = match change {
        FilterChange::Remove => {
            if old.is_none() {
                return Ok(Vec::new());
            }
            None
        }
        FilterChange::Enable { area } => {
            if area.sheet() != sheet {
                return Err(refusal("range belongs to another worksheet"));
            }
            if old.is_some() {
                return Err(refusal(
                    "already exists; remove it before choosing another range",
                ));
            }
            validate_editable_sheet(host, area.sheet(), edit)?;
            if target.is_some_and(|t| {
                t.header_rows == 0
                    || t.area.first() != area.first()
                    || t.area.last().column() != area.last().column()
                    || t.area.last().row() - t.totals_rows != area.last().row()
            }) {
                return Err(refusal("range must be the table header and data rows"));
            }
            Some(begin(host, area))
        }
        change => {
            let mut f = old
                .cloned()
                .or(seed)
                .ok_or("Select a range and enable AutoFilter first")?;
            validate_editable_sheet(host, f.area.sheet(), edit)?;
            if f.unsupported {
                return Err(refusal(
                    "has imported criteria or metadata whose editing is not modelled; the original XML is retained",
                ));
            }
            match change {
                FilterChange::Column { column, criteria } => {
                    if !(f.area.first().column()..=f.area.last().column()).contains(&column) {
                        return Err(refusal("column is outside its range"));
                    }
                    if let Some(criteria) = criteria {
                        f.columns.insert(column, criteria);
                    } else {
                        f.columns.remove(&column);
                    }
                }
                FilterChange::Clear => f.columns.clear(),
                FilterChange::Reapply => {}
                _ => unreachable!(),
            }
            match button {
                Some((column, true)) => {
                    f.hidden_buttons.remove(&column);
                }
                Some((column, false)) => {
                    f.hidden_buttons.insert(column);
                }
                None => {}
            }
            if !f.valid() {
                return Err(refusal("criteria exceed supported limits"));
            }
            if table.is_none() && !f.columns.is_empty() {
                let longer = with_rows_below(host, f.area);
                f.taken_in += longer.row_count() - f.area.row_count();
                f.area = longer;
            }
            f.filtered_rows = apply(
                host,
                &f,
                staged_styles.as_ref().unwrap_or(host.styles()),
                DetachedReadPolicy::DisplayedValues,
            )?;
            Some(f)
        }
    };
    if host
        .loaded()
        .sheet(sheet)
        .is_some_and(|s| s.geometry().outline_unsupported)
    {
        return Err("AutoFilter visibility with this imported outline is not modelled (dc-971p); nothing changed".into());
    }
    // Removal reaches only this check.
    validate_editable_sheet(host, sheet, edit)?;
    // A filter with criteria decides about all rows of its range: those hidden by hand show again, and a row hidden while
    // it is on counts as filtered (Excel 16.0.20729, engine cases creator-visibility-mixed and cw-rowcalc-swap).
    let rows_by_hand = match &next {
        Some(filter) if !filter.columns.is_empty() => shown_rows(host, filter),
        // Without its filter a line of totals that was hidden is hidden by hand.
        None => old
            .and_then(|old| totals_row(host, old.area).filter(|row| old.filtered_rows.contains(row)))
            .and_then(|row| {
                let format = host.model().definitions().axis_layouts().get(sheet, calc_doc_model::Axis::Rows, row);
                calc_doc_model::AxisFormatEdit::new(sheet, calc_doc_model::Axis::Rows, row, format.with_hidden(true))
            })
            .map(CellEdit::AxisFormat)
            .into_iter()
            .collect(),
        _ => Vec::new(),
    };
    // The last filter applied decides about the rows of its range: one that it shows is hidden by no other filter any
    // more (Excel 16.0.20729, engine cases ms-sortkeys-adjacent, -gone and -tableright).
    let decides = |filter: &&AutoFilter| !filter.columns.is_empty() || !filter.filtered_rows.is_empty();
    let shown_now = next.as_ref().filter(decides).or(old.filter(decides)).map(|filter| {
        let hidden = next.as_ref().map(|filter| filter.filtered_rows.clone()).unwrap_or_default();
        (filter.area.first().row() + 1..=filter.area.last().row(), hidden)
    });
    let show_in = |filter: &mut AutoFilter| {
        if let Some((rows, hidden)) = &shown_now {
            filter.filtered_rows.retain(|row| !rows.contains(row) || hidden.contains(row));
        }
    };
    let definitions = host.model().definitions();
    let mut tables = definitions.tables().to_vec();
    for other in tables.iter_mut().filter(|other| other.sheet == sheet && Some(other.part.as_str()) != table) {
        if let Some(filter) = &mut other.filter {
            show_in(filter);
        }
    }
    let mut own = definitions.auto_filter(sheet).cloned();
    match table {
        Some(part) => {
            tables.iter_mut().find(|t| t.part == part).unwrap().filter = next;
            if let Some(filter) = &mut own {
                show_in(filter);
            }
        }
        None => own = next,
    }
    let mut edits = Vec::new();
    if tables != definitions.tables() {
        edits.push(CellEdit::Tables(tables));
    }
    if own.as_ref() != definitions.auto_filter(sheet) {
        edits.push(CellEdit::AutoFilter { sheet, filter: own });
    }
    if let Some(styles) = staged_styles.filter(|s| s != host.styles().as_ref()) {
        edits.insert(0, CellEdit::Styles(std::sync::Arc::new(styles)));
    }
    edits.extend(rows_by_hand);
    Ok(edits)
}

/// The rows below the header of `filter` that are hidden by hand, shown.
fn shown_rows(host: &HostState, filter: &AutoFilter) -> Vec<CellEdit> {
    use calc_doc_model::{Axis, AxisFormatEdit};
    let (sheet, first, last) = (filter.area.sheet(), filter.area.first().row() + 1, filter.area.last().row());
    let layouts = host.model().definitions().axis_layouts();
    let bands = layouts.bands(sheet, Axis::Rows).filter(|(row, format)| (first..=last).contains(row) && format.hidden());
    bands
        .filter_map(|(row, format)| AxisFormatEdit::new(sheet, Axis::Rows, row, format.with_hidden(false)))
        .map(CellEdit::AxisFormat)
        .collect()
}

/// `bands` of rows of `sheet` hidden or shown under the filters that are on: which rows a filter now hides, as edits,
/// where that changes. The rows it has are not hidden by hand. Excel shows rows that a filter hides when all rows named
/// at once are hidden; with one among them that shows already it leaves those that the filter hides (16.0.20729, engine
/// cases cw-showmix-* and show-rows-filter).
pub(crate) fn hidden_under_filters(host: &HostState, sheet: SheetId, bands: &[(u32, u32)], hidden: bool) -> (Vec<CellEdit>, BTreeSet<u32>) {
    let definitions = host.model().definitions();
    let mut taken = BTreeSet::new();
    let shows_already = |&(first, last): &(u32, u32)| {
        if definitions.axis_layouts().rows_hidden_by_default(sheet) {
            return (first..=last).any(|row| !definitions.band_hidden(sheet, calc_doc_model::Axis::Rows, row));
        }
        definitions.hidden_rows(sheet, first, last).count() < (last - first + 1) as usize
    };
    if !hidden && bands.iter().any(shows_already) {
        return (Vec::new(), taken);
    }
    let mut changed = |filter: &AutoFilter| {
        if filter.columns.is_empty() || filter.unsupported || filter.area.sheet() != sheet {
            return None;
        }
        let (top, bottom) = (filter.area.first().row() + 1, last_decided_row(host, filter.area));
        let mut next = filter.clone();
        for row in bands.iter().flat_map(|&(first, last)| first.max(top)..=last.min(bottom)) {
            taken.insert(row);
            if hidden {
                next.filtered_rows.insert(row);
            } else {
                next.filtered_rows.remove(&row);
            }
        }
        (next.filtered_rows != filter.filtered_rows).then_some(next)
    };
    let mut edits = Vec::new();
    if let Some(filter) = definitions.auto_filter(sheet).and_then(&mut changed) {
        edits.push(CellEdit::AutoFilter { sheet, filter: Some(filter) });
    }
    let mut tables = definitions.tables().to_vec();
    let mut any = false;
    for table in &mut tables {
        if let Some(filter) = table.filter.as_ref().and_then(&mut changed) {
            table.filter = Some(filter);
            any = true;
        }
    }
    if any {
        edits.push(CellEdit::Tables(tables));
    }
    (edits, taken)
}

/// The filters that lose a condition with the columns that `edits` delete from a sheet: the sheet, the part of the
/// table that has the filter, and the rows that the other conditions hide.
pub(crate) fn without_deleted_columns(host: &HostState, edits: &[CellEdit]) -> Result<Vec<(SheetId, Option<String>, BTreeSet<u32>)>, String> {
    let mut axes = edits.iter().filter_map(|edit| match edit {
        CellEdit::Axis(edit) => Some(*edit),
        _ => None,
    });
    let (Some(edit), None) = (axes.next(), axes.next()) else { return Ok(Vec::new()) };
    if edit.axis() != calc_doc_model::Axis::Columns || edit.change() != calc_doc_model::AxisChange::Delete {
        return Ok(Vec::new());
    }
    let gone = edit.first()..=edit.last();
    let definitions = host.model().definitions();
    let tables = definitions.tables().iter().filter(|table| table.sheet == edit.sheet())
        .filter_map(|table| Some((Some(table.part.clone()), table.filter.as_ref()?)));
    tables.chain(definitions.auto_filter(edit.sheet()).map(|filter| (None, filter)))
        .filter(|(_, filter)| !filter.unsupported && filter.columns.keys().any(|column| gone.contains(column)))
        .map(|(part, filter)| {
            let mut left = filter.clone();
            left.columns.retain(|column, _| !gone.contains(column));
            Ok((edit.sheet(), part, apply(host, &left, host.styles(), DetachedReadPolicy::DisplayedValues)?))
        })
        .collect()
}

/// One comparison of a custom filter, with COUNTIF's plan for it. Equality differs from COUNTIF's for texts (Excel
/// 16.0.20729, engine cases creator-filterkey-*).
struct CustomTerm<P> {
    /// Whether it is `=` or `<>`, and then whether it asks for equality.
    equality: Option<bool>,
    /// What it compares with, without the spaces at its end and in small letters.
    value: Vec<char>,
    /// Whether that is a number, a logical value or an error rather than a text.
    typed: bool,
    /// Whether spaces stood at its end.
    spaces: bool,
    plan: P,
}

impl<P> CustomTerm<P> {
    fn new(predicate: &FilterPredicate, number: bool, plan: P) -> Self {
        let own = predicate.value.trim_end_matches(' ');
        let folded = own.to_uppercase();
        let error = || {
            let tree = calc_fml::parse_formula(&folded);
            tree.diagnostics().is_empty()
                && tree.expression().is_some_and(|node| node.kind() == calc_fml::syntax::SyntaxKind::ErrorLiteralExpr)
        };
        Self {
            equality: match predicate.operator {
                FilterOperator::Equal => Some(true),
                FilterOperator::NotEqual => Some(false),
                _ => None,
            },
            value: own.to_lowercase().chars().collect(),
            typed: number || matches!(folded.as_str(), "TRUE" | "FALSE") || error(),
            spaces: own != predicate.value,
            plan,
        }
    }

    /// What it says of a cell that shows `shown`, where it asks for one text, or for blanks or everything but blanks:
    /// numbers are then found by the text that their format gives them, `=03` and not `=3` where 3 is shown as 03 (Excel,
    /// engine cases ms-digitkey-mask*, -exact* and -fmt*).
    fn of_shown(&self, shown: impl FnOnce() -> Result<String, String>) -> Result<Option<bool>, String> {
        let equal = match self.equality {
            Some(true) if !self.value.iter().any(|unit| matches!(unit, '*' | '?' | '~')) => true,
            Some(false) if self.value.is_empty() && !self.spaces => false,
            _ => return Ok(None),
        };
        let shown: Vec<char> = shown()?.trim_matches(' ').to_lowercase().chars().collect();
        Ok(Some((shown == self.value) == equal))
    }

    /// What it says of `value`, where that is not what COUNTIF says: the spaces around a text do not count, a text of
    /// spaces is blank, and a text equals a number, logical value or error that is spelled like it, `2` but not `02`.
    fn of_text(&self, value: &crate::value::CalcValue) -> Option<bool> {
        let equal = self.equality?;
        let CoreRef::Text(text) = value.core_ref() else { return None };
        if self.typed && !equal {
            return None;
        }
        let text = text.to_string_lossy();
        let own = text.trim_matches(' ');
        if !self.typed && !self.spaces && own == text && !(own.is_empty() && self.value.is_empty()) {
            return None;
        }
        let own: Vec<char> = own.to_lowercase().chars().collect();
        // Without a `*` or `?` a `~` is a `~`, as for COUNTIF.
        let literal = self.typed || !self.value.iter().any(|unit| matches!(unit, '*' | '?'));
        Some(if literal { own == self.value } else { matches_pattern(&self.value, &own) } == equal)
    }
}

/// Whether `text` is as `pattern` says, in which `*` is any characters, `?` is one, and `~` takes the next as it is; one at
/// the end is nothing.
fn matches_pattern(pattern: &[char], text: &[char]) -> bool {
    // The places in the pattern that the text read so far may lead to.
    let after_stars = |mut places: BTreeSet<usize>| {
        let mut from: Vec<usize> = places.iter().copied().collect();
        while let Some(place) = from.pop() {
            let nothing = match pattern.get(place) {
                Some('*') => true,
                Some('~') => place + 1 == pattern.len(),
                _ => false,
            };
            if nothing && places.insert(place + 1) {
                from.push(place + 1);
            }
        }
        places
    };
    let mut places = after_stars(BTreeSet::from([0]));
    for unit in text {
        let next = places.iter().filter_map(|&place| match pattern.get(place)? {
            '*' => Some(place),
            '?' => Some(place + 1),
            '~' => (pattern.get(place + 1) == Some(unit)).then_some(place + 2),
            own => (own == unit).then_some(place + 1),
        });
        places = after_stars(next.collect());
    }
    places.contains(&pattern.len())
}

pub(crate) fn apply(
    host: &HostState,
    filter: &AutoFilter,
    styles: &calc_doc_model::StyleTable,
    value_policy: DetachedReadPolicy,
) -> Result<BTreeSet<u32>, String> {
    if filter.columns.is_empty() {
        return Ok(BTreeSet::new());
    }
    let first = filter.area.first().row() + 1;
    let mut work = filter
        .columns
        .values()
        .map(|c| match c {
            // Texts are looked up, and so are date groups, with one lookup for each length of a group.
            FilterCriteria::Values { .. } => 1,
            FilterCriteria::Dates { .. } => 7,
            FilterCriteria::Top { .. }
            | FilterCriteria::Color { .. }
            | FilterCriteria::Icon { .. }
            | FilterCriteria::Average { .. }
            | FilterCriteria::Calendar { .. } => 1,
            FilterCriteria::Custom { predicates, .. } => predicates.len(),
        })
        .sum::<usize>();
    if work.saturating_mul(filter.area.row_count() as usize) > 50_000_000 {
        return Err(refusal(
            "criteria need more than 50000000 row comparisons; use fewer values or a smaller range",
        ));
    }
    let cells: Vec<_> = filter
        .columns
        .keys()
        .flat_map(|col| {
            (first..=filter.area.last().row())
                .map(move |row| CellKey::new(filter.area.sheet(), row, *col).unwrap())
        })
        .collect();
    let policy = if filter.columns.values().any(|criteria| {
        matches!(
            criteria,
            FilterCriteria::Color { .. } | FilterCriteria::Icon { .. }
        )
    }) {
        DetachedReadPolicy::CurrentValues
    } else {
        value_policy
    };
    let context = DetachedEvaluationContext::new_with_numeric_mode(
        &host.engine,
        host.model(),
        policy,
        &host.options.numeric,
    )
    .map_err(refusal)?;
    if cells.into_iter().any(|at| context.read_cell(at).is_err()) {
        let detail = if policy == DetachedReadPolicy::DisplayedValues {
            "needs displayed formula values; calculate the range before applying criteria"
        } else {
            "needs current calculated values; calculate the range before applying criteria"
        };
        return Err(refusal(detail));
    }
    let mut plans = Vec::new();
    let mut customs = Vec::new();
    let mut listed = Vec::new();
    let mut colors = Vec::new();
    let mut unlike_icon = BTreeSet::new();
    let mut conditional_current = false;
    let mut additional_pointwise = None;
    for (col, criteria) in &filter.columns {
        if let FilterCriteria::Icon { set, index } = criteria {
            let rows: Vec<_> = (first..=filter.area.last().row()).collect();
            let cells: Vec<_> = rows
                .iter()
                .map(|row| CellKey::new(filter.area.sheet(), *row, *col).unwrap())
                .collect();
            let marks = cell_marks(host, filter.area.sheet(), &cells, MarkKind::Icon)?;
            unlike_icon.extend(
                rows.into_iter()
                    .zip(marks)
                    .filter(|(_, mark)| match (mark, index) {
                        (CellMark::Icon(Some((shown, at))), Some(index)) => {
                            shown != set || *at != *index as usize
                        }
                        (CellMark::Icon(icon), None) => icon.is_some(),
                        _ => true,
                    })
                    .map(|(row, _)| row),
            );
            continue;
        }
        if let FilterCriteria::Values { values, blank } | FilterCriteria::Dates { values, blank, .. } = criteria {
            let texts: BTreeSet<String> = values.iter().map(|text| text.to_lowercase()).collect();
            let groups: BTreeSet<&[u16]> = match criteria {
                FilterCriteria::Dates { groups, .. } => groups.iter().map(Vec::as_slice).collect(),
                _ => BTreeSet::new(),
            };
            listed.push((*col, texts, groups, *blank));
            continue;
        }
        if let FilterCriteria::Color { dxf_id, cell_color } = criteria {
            let area = GridArea::new(
                CellKey::new(filter.area.sheet(), first, *col).unwrap(),
                CellKey::new(filter.area.sheet(), filter.area.last().row(), *col).unwrap(),
            )
            .unwrap();
            if host.loaded().sheet(area.sheet()).is_some_and(|sheet| {
                (sheet.review().conditional_extensions
                    && sheet
                        .review()
                        .conditional_extension_areas
                        .as_ref()
                        .is_none_or(|areas| {
                            host.current_areas(area.sheet(), areas)
                                .iter()
                                .any(|a| a.intersection(area).is_some())
                        }))
                    || sheet.conditional_formats().iter().any(|block| {
                        block.unread_container
                            && (block.areas.is_empty()
                                || host
                                    .current_areas(area.sheet(), &block.areas)
                                    .iter()
                                    .any(|a| a.intersection(area).is_some()))
                    })
            }) {
                return Err(refusal(
                    "colour filtering with unread conditional formatting or conditional extensions is not modelled",
                ));
            }
            for source in host
                .model()
                .definitions()
                .conditional_rules(area.sheet())
                .iter()
                .filter(|rule| rule.areas.iter().any(|a| a.intersection(area).is_some()))
            {
                // Detached painting may inspect a held manual-mode observation. Authoring new
                // visibility needs current values; until per-rule read certificates are exposed,
                // require the workbook's published formula results to be current.
                if !conditional_current {
                    if context.all_formula_values_current() != Some(true) {
                        return Err(refusal(
                            "needs current calculated conditional-format values; calculate the workbook first",
                        ));
                    }
                    conditional_current = true;
                }
                work = work.saturating_add(1);
                if work.saturating_mul(filter.area.row_count() as usize) > 50_000_000 {
                    return Err(refusal(
                        "conditional colour criteria need more than 50000000 row comparisons",
                    ));
                }
                let rule = calc_doc::conditional_rule(source)
                    .map_err(|_| refusal("a conditional colour rule cannot be interpreted"))?;
                // Additional stored predicates share the bounded source validation used by
                // row movement. Existing cellIs/expression admission stays unchanged.
                let supported = matches!(rule.kind.as_str(), "cellIs" | "expression")
                    || *additional_pointwise.get_or_insert_with(|| {
                        crate::copy_metadata::pointwise_rules_only(host, area.sheet())
                    });
                if rule.unread || !supported {
                    return Err(refusal(
                        "colour filtering with this conditional rule is not modelled",
                    ));
                }
                if rule.dxf.is_some() || rule.format.is_some() {
                    let dxf = rule
                        .differential(host.styles())
                        .ok_or_else(|| refusal("a conditional colour format is unavailable"))?;
                    // The shared conditional look represents explicit solid colours. Patterned
                    // fills, automatic colours and fill removal need a richer look before filtering.
                    let color = if *cell_color {
                        if let Some(fill) = &dxf.fill {
                            if fill.gradient.is_some()
                                || !fill.other_children.is_empty()
                                || !matches!(fill.pattern_type.as_deref(), None | Some("solid"))
                            {
                                return Err(refusal(
                                    "colour filtering on conditional pattern fills is not modelled",
                                ));
                            }
                            Some(
                                fill.fg_color
                                    .as_ref()
                                    .or(fill.bg_color.as_ref())
                                    .ok_or_else(|| {
                                        refusal("a conditional fill colour is unavailable")
                                    })?,
                            )
                        } else {
                            None
                        }
                    } else {
                        dxf.font.as_ref().and_then(|font| font.color.as_ref())
                    };
                    if let Some(color) = color {
                        if color.auto || crate::conditional::resolve(host, color).is_none() {
                            return Err(refusal("a conditional colour cannot be resolved"));
                        }
                        color_value(host, Some(color))?;
                    }
                }
            }
            let dxf = styles
                .differential_formats
                .get(*dxf_id as usize)
                .ok_or_else(|| refusal("colour filter format is unavailable"))?;
            let color = if *cell_color {
                fill_color(host, dxf.fill.as_ref())?
            } else {
                font_color(host, dxf.font.as_ref())?
            };
            colors.push((
                *col,
                *cell_color,
                color,
                host.conditional_formats_for(area, &context),
            ));
            continue;
        }
        let origin = CellKey::new(filter.area.sheet(), first, *col).unwrap();
        let cell = label(origin);
        let count = |criterion: String| format!("COUNTIF({cell},{})", quote(&criterion));
        let formula = match criteria {
            FilterCriteria::Top {
                top,
                percent,
                value,
            } => {
                let start = label(origin).trim_end_matches(char::is_numeric).to_owned();
                let range = format!("${start}${first}:${start}${}", filter.area.last().row());
                let k = if *percent {
                    format!("ROUNDUP(COUNT({range})*{value}/100,0)")
                } else {
                    value.clone()
                };
                let cutoff = format!(
                    "IF(COUNT({range})=0,0,{}({},6,{range},MIN(COUNT({range}),MAX(1,{k}))))",
                    file_call_name(calc_catalogue::ported::subtotal::AGGREGATE),
                    if *top { 14 } else { 15 }
                );
                let cutoff_value = context
                    .compile(&cutoff, origin, calc_fml::FormulaForm::Legacy)
                    .map_err(|e| refusal(e))?
                    .evaluate_in(&context, origin)
                    .map_err(|e| refusal(e))?;
                let cutoff = cutoff_value
                    .as_number()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| refusal("could not calculate a numeric Top/Bottom cutoff"))?;
                format!(
                    "AND(ISNUMBER({cell}),IFERROR({cell}{}{cutoff},FALSE))",
                    if *top { ">=" } else { "<=" }
                )
            }
            FilterCriteria::Calendar { period, .. } => {
                // The period test swallows errors, so a missing clock must refuse here. Q1-Q4 and
                // M1-M12 compare the date's own quarter or month and need no clock.
                if !is_clock_free_period(period) {
                    let today = context
                        .compile("TODAY()", origin, calc_fml::FormulaForm::Legacy)
                        .map_err(|e| refusal(e))?
                        .evaluate_in(&context, origin)
                        .map_err(|e| refusal(e))?;
                    if today.as_number().is_none_or(|n| !n.is_finite()) {
                        return Err(refusal(
                            "needs the clock for a date period, and none is set",
                        ));
                    }
                }
                calendar_formula(&cell, period)?
            }
            FilterCriteria::Average { above, .. } => {
                let start = label(origin).trim_end_matches(char::is_numeric).to_owned();
                let range = format!("${start}${first}:${start}${}", filter.area.last().row());
                format!(
                    "AND(ISNUMBER({cell}),IFERROR({cell}{}{}(1,6,{range}),FALSE))",
                    if *above { ">" } else { "<" },
                    file_call_name(calc_catalogue::ported::subtotal::AGGREGATE)
                )
            }
            FilterCriteria::Values { .. } | FilterCriteria::Dates { .. } | FilterCriteria::Color { .. } | FilterCriteria::Icon { .. } => {
                unreachable!()
            }
            FilterCriteria::Custom { and, predicates } => {
                let compiled = |formula: &str| {
                    context
                        .compile(formula, origin, calc_fml::FormulaForm::Legacy)
                        .map_err(|e| refusal(format!("could not compile its criteria: {e}")))
                };
                let mut terms = Vec::new();
                for predicate in predicates {
                    // A price in euros is a number for a filter in every region, which it is not for COUNTIF.
                    let euros = if predicate.operator != FilterOperator::Equal && predicate.value.contains('€') {
                        let read = compiled(&format!("VALUE({})", quote(&predicate.value)))?;
                        read.evaluate_in(&context, origin).ok().and_then(|read| read.as_number()).map(|number| number.to_string())
                    } else {
                        None
                    };
                    let value = euros.as_ref().unwrap_or(&predicate.value);
                    let plan = compiled(&format!("{}>0", count(format!("{}{value}", predicate.operator.symbol()))))?;
                    let number = predicate.value.trim().parse::<f64>().is_ok_and(f64::is_finite) || {
                        // A date, a percentage or a number with separators. A text such as `*n*` can be refused.
                        let read = compiled(&format!("ISNUMBER(VALUE({}))", quote(&predicate.value)))?;
                        read.evaluate_in(&context, origin).is_ok_and(|read| read.as_logical() == Some(true))
                    };
                    terms.push(CustomTerm::new(predicate, number, plan));
                }
                customs.push((*col, *and, terms));
                continue;
            }
        };
        let plan = context
            .compile(&formula, origin, calc_fml::FormulaForm::Legacy)
            .map_err(|e| refusal(format!("could not compile its criteria: {e}")))?;
        plans.push((*col, plan));
    }
    let mut hidden = BTreeSet::new();
    for row in first..=filter.area.last().row() {
        for (col, texts, groups, blank) in &listed {
            let at = CellKey::new(filter.area.sheet(), row, *col).unwrap();
            if unreadable(host, at) {
                return Err(refusal("cannot read unloaded data"));
            }
            let value = context.read_cell(at).map_err(refusal)?;
            let text = criterion_text(host, at, &value)?;
            // A plain number does not count for the date it would be (Excel, dc-2y7n7).
            let grouped = || {
                let date = value.as_number().filter(|_| !groups.is_empty() && dated(host, at)).and_then(|number| menu::date_parts(host, number));
                date.is_some_and(|date| (1..=date.len()).any(|length| groups.contains(&date[..length])))
            };
            // The list names a text without the spaces at its end (see `read_filter_values`).
            let trimmed = || matches!(value.core_ref(), CoreRef::Text(_)) && texts.contains(&text.trim_end_matches(' ').to_lowercase());
            if !(if text.is_empty() { *blank } else { texts.contains(&text.to_lowercase()) || trimmed() || grouped() }) {
                hidden.insert(row);
                break;
            }
        }
        for (col, plan) in &plans {
            if hidden.contains(&row) {
                break;
            }
            let at = CellKey::new(filter.area.sheet(), row, *col).unwrap();
            if unreadable(host, at) {
                return Err(refusal("cannot read unloaded data"));
            }
            let result = plan
                .evaluate_in(&context, at)
                .map_err(|e| refusal(format!("requires calculated formula values: {e}")))?;
            match result.as_logical() {
                Some(true) => {}
                Some(false) => {
                    hidden.insert(row);
                    break;
                }
                None => return Err(refusal("criteria did not return a logical result")),
            }
        }
        for (col, and, terms) in &customs {
            if hidden.contains(&row) {
                break;
            }
            let at = CellKey::new(filter.area.sheet(), row, *col).unwrap();
            if unreadable(host, at) {
                return Err(refusal("cannot read unloaded data"));
            }
            let value = context.read_cell(at).map_err(refusal)?;
            let mut shows = *and;
            for term in terms {
                let by_text = match term.of_shown(|| shown_text(host, at, &value))? {
                    None => term.of_text(&value),
                    met => met,
                };
                let met = match by_text {
                    Some(met) => met,
                    None => {
                        let result = term.plan.evaluate_in(&context, at);
                        let result = result.map_err(|e| refusal(format!("requires calculated formula values: {e}")))?;
                        result.as_logical().ok_or_else(|| refusal("criteria did not return a logical result"))?
                    }
                };
                shows = if *and { shows && met } else { shows || met };
            }
            if !shows {
                hidden.insert(row);
            }
        }
        if !hidden.contains(&row) {
            for (col, cell_color, expected, formats) in &colors {
                let at = CellKey::new(filter.area.sheet(), row, *col).unwrap();
                let actual = effective_filter_color(host, at, *cell_color, formats, &context)?;
                if &actual != expected {
                    hidden.insert(row);
                    break;
                }
            }
        }
    }
    hidden.extend(unlike_icon);
    // A row that was hidden before stays so (engine cases ms-digitkey-end*).
    if let Some(row) = totals_row(host, filter.area) {
        if host.model().definitions().band_hidden(filter.area.sheet(), calc_doc_model::Axis::Rows, row) {
            hidden.insert(row);
        } else {
            hidden.remove(&row);
        }
    }
    let last = last_decided_row(host, filter.area);
    hidden.retain(|row| *row <= last);
    Ok(hidden)
}

/// The last row that a filter over `area` decides about: a worksheet's own leaves the rows below what the sheet uses as
/// they are (Excel 16.0.20729, engine cases ms-fitpaths-dfhidden and -dfreverse). Of a table it is taken to be the last.
fn last_decided_row(host: &HostState, area: GridArea) -> u32 {
    let last = area.last().row();
    if host.model().definitions().tables().iter().any(|table| table.area.intersection(area).is_some()) {
        return last;
    }
    last.min(host.used_extent(area.sheet()).map_or(0, |used| used.last().row()))
}

/// The last row of a worksheet's AutoFilter where it is a line of totals, which a filter leaves as it is: a cell of it
/// holds one SUBTOTAL and nothing else, so neither `(SUBTOTAL(9,B2:B9))` nor `SUBTOTAL(9,B2:B9)+0`. Rows below what the
/// sheet uses do not count (Excel, engine cases ms-digitkey-last* and -trail*). In a table the totals row is outside the
/// filter, and a data row with a SUBTOTAL is like any other.
pub(crate) fn totals_row(host: &HostState, area: GridArea) -> Option<u32> {
    use calc_fml::syntax::SyntaxKind;
    if host.model().definitions().tables().iter().any(|table| table.area.contains(area.first())) {
        return None;
    }
    let row = area.last().row().min(host.extent_used(area.sheet(), true, false)?.last().row());
    let totals = (area.first().column()..=area.last().column()).any(|column| {
        let at = CellKey::new(area.sheet(), row, column).expect("a column of the filter");
        let Some(crate::CellInput::Formula(formula)) = host.model().cell(at) else { return false };
        let text = formula.text().to_string_lossy();
        text.to_ascii_uppercase().contains("SUBTOTAL") && {
            let tree = calc_fml::parse_formula(&text);
            tree.expression().is_some_and(|node| {
                node.kind() == SyntaxKind::CallExpr
                    && node.tokens().first().is_some_and(|name| name.text().eq_ignore_ascii_case("SUBTOTAL"))
            })
        }
    });
    (totals && row > area.first().row()).then_some(row)
}

/// The text that the cell shows, whatever the column's width, and nothing where its format shows nothing.
fn shown_text(host: &HostState, at: CellKey, value: &crate::value::CalcValue) -> Result<String, String> {
    match value.core_ref() {
        CoreRef::Text(_) | CoreRef::Number(_) => crate::automation::WorkbookAutomation::value_in_width(host, value, at, None)
            .or_else(|_| criterion_text(host, at, value)),
        _ => criterion_text(host, at, value),
    }
}

/// Whether nothing is known of what the cell shows: the value a file holds for a spilled cell is known (dc-v3ikr.53), and
/// so is the blank where the array of the file fills fewer cells now.
fn unreadable(host: &HostState, at: CellKey) -> bool {
    let definitions = host.model().definitions();
    if !definitions.not_available(at, host.model().cell(at).is_some()) {
        return false;
    }
    let anchor = definitions.array_containing(at).map(|array| array.anchor()).filter(|_| definitions.unloaded(at).is_none());
    let Ok(page) = crate::project(host, &crate::ProjectionRequest { cells: std::iter::once(at).chain(anchor).collect() }) else { return true };
    let shows = |at: CellKey| page.cells().iter().any(|cell| cell.at() == at && cell.value().shown().is_some());
    !shows(at) && !anchor.is_some_and(shows)
}
fn filter_on_header(host: &HostState, at: CellKey) -> Option<(&AutoFilter, Option<&str>)> {
    let definitions = host.model().definitions();
    let header = |filter: &AutoFilter| {
        let area = filter.area;
        area.sheet() == at.sheet()
            && area.first().row() == at.row()
            && (area.first().column()..=area.last().column()).contains(&at.column())
    };
    definitions
        .tables()
        .iter()
        .find_map(|table| {
            let filter = table.filter.as_ref()?;
            header(filter).then_some((filter, Some(table.part.as_str())))
        })
        .or_else(|| {
            definitions
                .auto_filter(at.sheet())
                .filter(|filter| header(filter))
                .map(|filter| (filter, None))
        })
}

/// The worksheet or table AutoFilter range for one of its header cells.
pub fn filter_header_area(host: &HostState, at: CellKey) -> Option<GridArea> {
    filter_on_header(host, at).filter(|(filter, _)| filter.has_button(at.column())).map(|(filter, _)| filter.area)
}

/// The filter that a slicer would begin in the table without one whose header is `at`, and that table's part.
fn slicer_filter(host: &HostState, at: CellKey) -> Option<(GridArea, &str)> {
    let table = host.model().definitions().tables().iter()
        .find(|table| table.sheet == at.sheet() && table.filter.is_none() && table.area.contains(at))?;
    crate::slicers::filters_column(host, at).then(|| table_filter_area(table)).flatten().map(|area| (area, table.part.as_str()))
}

/// Prepare a worksheet or table's value choices through the existing AutoFilter command.
pub fn prepare_filter_header(
    host: &HostState,
    at: CellKey,
    values: Vec<String>,
    blank: bool,
    clear: bool,
) -> Result<Vec<CellEdit>, String> {
    if clear {
        return prepare_filter_criteria(host, at, None);
    }
    let begun;
    let (filter, table) = match (filter_on_header(host, at), slicer_filter(host, at)) {
        (Some(held), _) => held,
        (None, Some((area, table))) => {
            begun = AutoFilter::new(area);
            (&begun, Some(table))
        }
        (None, None) => return Err("Select an AutoFilter header first".into()),
    };
    let listed = collect_filter_values(host, filter, table, at.column())?;
    let held = filter.columns.get(&at.column()).filter(|held| {
        let chosen: BTreeSet<&str> = values.iter().map(String::as_str).collect();
        // The boxes as the filter ticks them say nothing new. Read as choices they could say more than it does: a date
        // that it lets through by its text would be chosen as a date, or with its whole year.
        matches!(held, FilterCriteria::Values { .. } | FilterCriteria::Dates { .. })
            && listed.values.iter().all(|value| value.chosen == chosen.contains(value.text.as_str()))
            && chosen.is_subset(&listed.values.iter().map(|value| value.text.as_str()).collect())
            && (!listed.has_blank || listed.blank == blank)
    });
    let criteria = match held {
        Some(held) => without_gone_values(host, &AutoFilter { area: reached(host, filter.area, table), ..filter.clone() }, at.column(), held)?,
        None => menu::chosen_criteria(&listed.values, values.clone(), blank),
    };
    prepare_filter_criteria(host, at, Some(criteria))
}

/// The criterion `held` of a column without what no cell of it has any more: OK in the unchanged list drops that (Excel
/// 16.0.20729, 1 January 2027).
fn without_gone_values(host: &HostState, filter: &AutoFilter, column: u32, held: &FilterCriteria) -> Result<FilterCriteria, String> {
    let same = |text: &str| text.trim_end_matches(' ').to_lowercase();
    let cells = (filter.area.first().row() + 1..=filter.area.last().row())
        .map(|row| CellKey::new(filter.area.sheet(), row, column).unwrap())
        .collect();
    let page = crate::project(host, &ProjectionRequest { cells }).map_err(|e| e.to_string())?;
    let (mut texts, mut days, mut empty) = (BTreeSet::new(), BTreeSet::new(), false);
    for cell in page.cells() {
        let text = filter_value_text(host, cell.at(), cell.value())?;
        empty |= text.is_empty();
        texts.insert(same(&text));
        if let Some(CoreRef::Number(number)) = cell.value().shown().as_ref().map(|value| value.core_ref())
            && dated(host, cell.at())
            && let Some(parts) = menu::date_parts(host, number)
        {
            days.extend((1..=parts.len()).map(|length| parts[..length].to_vec()));
        }
    }
    let left = |values: &[String]| values.iter().filter(|value| texts.contains(&same(value))).cloned().collect::<Vec<_>>();
    let kept = match held {
        FilterCriteria::Values { values, blank } => FilterCriteria::Values { values: left(values), blank: *blank && empty },
        FilterCriteria::Dates { groups, values, blank } => FilterCriteria::Dates {
            groups: groups.iter().filter(|group| days.contains(*group)).cloned().collect(),
            values: left(values),
            blank: *blank && empty,
        },
        other => other.clone(),
    };
    Ok(match &kept {
        FilterCriteria::Values { values, blank: false } if values.is_empty() => held.clone(),
        FilterCriteria::Dates { groups, values, blank } if groups.is_empty() => match values.is_empty() && !blank {
            true => held.clone(),
            false => FilterCriteria::Values { values: values.clone(), blank: *blank },
        },
        _ => kept,
    })
}

/// Distinct texts the cells show, including rows excluded by other columns. A cell without a
/// value refuses.
pub fn filter_values(
    host: &HostState,
    sheet: SheetId,
    column: u32,
) -> Result<(Vec<(String, bool)>, bool), String> {
    filter_values_for(host, sheet, None, column)
}
/// List AutoFilter choices for a one-based worksheet column.
///
/// Pass the table's package part name to query a table filter, or `None` for
/// the worksheet filter. Each returned pair contains the choice text and whether
/// it is selected by the column's criterion. The final flag is the blank choice's
/// selection state. Other columns' criteria do not limit these choices.
///
/// # Errors
/// Returns an error if the filter or column is unavailable, the values need
/// calculation, or the list exceeds 10,000 distinct choices.
pub fn filter_values_for(
    host: &HostState,
    sheet: SheetId,
    table: Option<&str>,
    column: u32,
) -> Result<(Vec<(String, bool)>, bool), String> {
    let f = if let Some(part) = table {
        host.model()
            .definitions()
            .tables()
            .iter()
            .find(|t| t.sheet == sheet && t.part == part)
            .and_then(|t| t.filter.as_ref())
    } else {
        host.model().definitions().auto_filter(sheet)
    }
    .ok_or("Enable AutoFilter first")?;
    let options = collect_filter_values(host, f, table, column)?;
    Ok((options.values.into_iter().map(|value| (value.text, value.chosen)).collect(), options.blank))
}

pub(crate) struct FilterValues {
    /// As Excel lists them: numbers by size, then texts, logical values and errors.
    pub(crate) values: Vec<FilterValue>,
    pub(crate) blank: bool,
    pub(crate) has_blank: bool,
    pub(crate) blank_has_data: bool,
    content: ColumnContent,
}

fn collect_filter_values(
    host: &HostState,
    f: &AutoFilter,
    table: Option<&str>,
    column: u32,
) -> Result<FilterValues, String> {
    validate_editable_sheet(host, f.area.sheet(), crate::ProtectedEdit::Filter)?;
    let reached = AutoFilter { area: reached(host, f.area, table), ..f.clone() };
    read_filter_values(host, &reached, column, false)
}

/// As [`collect_filter_values`], also on a protected sheet. With `others` a value tells whether the filters of the other
/// columns leave a row with it.
pub(crate) fn read_filter_values(host: &HostState, f: &AutoFilter, column: u32, others: bool) -> Result<FilterValues, String> {
    let sheet = f.area.sheet();
    if !(f.area.first().column()..=f.area.last().column()).contains(&column) {
        return Err(refusal("column is outside its range"));
    }
    let cells = (f.area.first().row() + 1..=f.area.last().row())
        .map(|r| CellKey::new(sheet, r, column).unwrap())
        .collect();
    let page = crate::project(host, &ProjectionRequest { cells }).map_err(|e| e.to_string())?;
    let excluded = if let Some(criteria) = f.columns.get(&column) {
        let mut single = AutoFilter::new(f.area);
        single.columns.insert(column, criteria.clone());
        apply(host, &single, host.styles(), DetachedReadPolicy::DisplayedValues)?
    } else {
        BTreeSet::new()
    };
    let elsewhere = if others {
        let mut others = f.clone();
        others.columns.remove(&column);
        apply(host, &others, host.styles(), DetachedReadPolicy::DisplayedValues)?
    } else {
        BTreeSet::new()
    };
    let mut blank_has_data = false;
    let mut blank = match f.columns.get(&column) {
        Some(FilterCriteria::Values { blank, .. } | FilterCriteria::Dates { blank, .. }) => *blank,
        Some(
            FilterCriteria::Custom { .. }
            | FilterCriteria::Top { .. }
            | FilterCriteria::Average { .. }
            | FilterCriteria::Calendar { .. }
            | FilterCriteria::Color { .. }
            | FilterCriteria::Icon { .. },
        ) => false,
        None => true,
    };
    // A filter does not tell small letters from capitals, so one entry stands for both. Nor does it regard spaces at
    // the end of a text: Excel's slicer has one button for "x" and "x " (16.0.20625, 25 December 2026, dc-p1ef1.11).
    // The file keeps only the text, so the number 7 and the text 7 are one entry too. A date is another.
    let mut values: BTreeMap<(bool, String), (u8, f64, FilterValue)> = BTreeMap::new();
    let mut has_blank = false;
    let mut timed = BTreeSet::new();
    let (mut texts, mut numbers, mut dates) = (0, 0, 0);
    for cell in page.cells() {
        let mut text = filter_value_text(host, cell.at(), cell.value())?;
        if matches!(cell.value().shown().as_ref().map(|value| value.core_ref()), Some(CoreRef::Text(_))) {
            let kept = text.trim_end_matches(' ').len();
            if kept > 0 {
                text.truncate(kept);
            }
        }
        let label = text.clone();
        let chosen = !excluded.contains(&cell.at().row());
        let has_data = !elsewhere.contains(&cell.at().row());
        if !text.is_empty() {
            let shown = cell.value().shown();
            let mut date = Vec::new();
            let (kind, number) = match shown.as_ref().map(|value| value.core_ref()) {
                Some(CoreRef::Number(number)) => {
                    if dated(host, cell.at()) {
                        dates += 1;
                        if let Some(parts) = menu::date_parts(host, number) {
                            if parts[3..] != [0; 3] {
                                timed.insert([parts[0], parts[1], parts[2]]);
                            }
                            date = parts.to_vec();
                            // Every date is an entry of its own, whatever its format shows of it, and another than the
                            // plain number of its day.
                            let [year, month, day, hour, minute, second] = parts;
                            text = format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}");
                        }
                    } else {
                        numbers += 1;
                    }
                    (0, number)
                }
                // TRUE and FALSE count with the numbers (Excel, dc-2y7n7).
                Some(CoreRef::Logical(_)) => {
                    numbers += 1;
                    (2, 0.0)
                }
                Some(CoreRef::Error(_)) => (3, 0.0),
                _ => {
                    texts += 1;
                    (1, 0.0)
                }
            };
            match values.entry((!date.is_empty(), text.to_lowercase())) {
                Entry::Occupied(mut held) => {
                    let (first, size, value) = held.get_mut();
                    value.chosen |= chosen;
                    value.has_data |= has_data;
                    // It stands where the number stands.
                    if kind < *first {
                        (*first, *size) = (kind, number);
                    }
                }
                Entry::Vacant(place) => {
                    place.insert((kind, number, FilterValue { text, label, chosen, date, has_data }));
                }
            }
        } else {
            has_blank = true;
            blank |= chosen;
            blank_has_data |= has_data;
        }
    }
    let mut values: Vec<_> = values.into_iter().map(|((_, text), (kind, number, value))| ((kind, text), (number, value))).collect();
    values.sort_by(|(a, _), (b, _)| a.cmp(b));
    // A cell can hold as its text what stands for a date here; the date then gets a text that no other entry has.
    let typed: BTreeSet<String> = values.iter().filter(|(_, (_, value))| value.date.is_empty()).map(|((_, text), _)| text.clone()).collect();
    for (_, (_, value)) in values.iter_mut().filter(|(_, (_, value))| !value.date.is_empty()) {
        while typed.contains(&value.text.to_lowercase()) {
            value.text.push(' ');
        }
    }
    // A day without times is listed whole.
    for (_, (_, value)) in &mut values {
        if value.date.get(..3).is_some_and(|day| !timed.iter().any(|timed| timed == day)) {
            value.date.truncate(3);
        }
    }
    values.sort_by(|((a, _), (x, _)), ((b, _), (y, _))| a.cmp(b).then(x.total_cmp(y)));
    let content = if texts >= numbers.max(dates) {
        ColumnContent::Text
    } else if dates > numbers {
        ColumnContent::Date
    } else {
        ColumnContent::Number
    };
    Ok(FilterValues { values: values.into_iter().map(|(_, (_, value))| value).collect(), blank, has_blank, blank_has_data, content })
}

/// Whether the cell's own font is bold, without its conditional formats.
pub(crate) fn is_bold(host: &HostState, at: CellKey) -> bool {
    let table = host.styles();
    let format = table.cell_formats.get(host.cell_style(at) as usize);
    let parent = format
        .and_then(|format| format.xf_id)
        .and_then(|index| table.cell_style_formats.get(index as usize));
    format
        .and_then(|format| format.font_id)
        .or_else(|| parent.and_then(|parent| parent.font_id))
        .and_then(|index| table.fonts.get(index as usize))
        .is_some_and(|font| font.bold)
}

/// The differential format that says this fill or font color, or none with an empty text; a new one where no other does.
fn color_format(styles: &mut calc_doc_model::StyleTable, cell_color: bool, color: &str) -> Result<u32, String> {
    let color = crate::format::color(color)?;
    let mut dxf = calc_doc_model::DifferentialFormat::default();
    if cell_color {
        dxf.fill = Some(calc_doc_model::Fill {
            pattern_type: Some(if color.is_some() { "solid" } else { "none" }.into()),
            fg_color: color,
            ..Default::default()
        });
    } else {
        let automatic = || calc_doc_model::StyleColor { auto: true, ..Default::default() };
        dxf.font = Some(calc_doc_model::Font { color: Some(color.unwrap_or_else(automatic)), ..Default::default() });
    }
    if let Some(id) = styles.differential_formats.iter().position(|old| *old == dxf) {
        return Ok(id as u32);
    }
    let id = u32::try_from(styles.differential_formats.len()).map_err(|_| refusal("has too many differential formats"))?;
    styles.differential_formats.push(dxf);
    Ok(id)
}

/// How a table or a filter remembers a sort by `mark`; a color gets its format in `styles`.
pub(crate) fn remembered_look(styles: &mut calc_doc_model::StyleTable, mark: &crate::SortMark) -> Result<SortedLook, String> {
    Ok(match mark {
        crate::SortMark::Fill(color) => SortedLook::Color { dxf_id: color_format(styles, true, color.as_deref().unwrap_or_default())?, cell_color: true },
        crate::SortMark::Font(color) => SortedLook::Color { dxf_id: color_format(styles, false, color.as_deref().unwrap_or_default())?, cell_color: false },
        crate::SortMark::Icon(Some((set, index))) => SortedLook::Icon { set: set.clone(), index: Some(*index as u32) },
        // As a filter by no icon is written.
        crate::SortMark::Icon(None) => SortedLook::Icon { set: "3Arrows".into(), index: None },
    })
}

/// The reverse of [`remembered_look`].
pub(crate) fn mark_of(host: &HostState, look: &SortedLook) -> Result<crate::SortMark, String> {
    Ok(match look {
        SortedLook::Color { dxf_id, cell_color } => {
            let format = host.styles().differential_formats.get(*dxf_id as usize).ok_or_else(|| refusal("sort color format is unavailable"))?;
            match cell_color {
                true => crate::SortMark::Fill(fill_color(host, format.fill.as_ref())?),
                false => crate::SortMark::Font(font_color(host, format.font.as_ref())?),
            }
        }
        SortedLook::Icon { set, index } => crate::SortMark::Icon(index.map(|index| (set.clone(), index as usize))),
    })
}

fn effective_filter_color(
    host: &HostState,
    at: CellKey,
    cell_color: bool,
    formats: &crate::ConditionalFormats,
    context: &DetachedEvaluationContext<'_>,
) -> Result<Option<String>, String> {
    let table = host.styles();
    let default_format = calc_doc_model::CellFormat::default();
    let id = host.cell_style(at);
    let format = table
        .cell_formats
        .get(id as usize)
        .or_else(|| (id == 0).then_some(&default_format))
        .ok_or_else(|| refusal("cell format is unavailable"))?;
    let parent = format
        .xf_id
        .and_then(|i| table.cell_style_formats.get(i as usize));
    let mut actual = if cell_color {
        let index = format
            .fill_id
            .or_else(|| parent.and_then(|p| p.fill_id))
            .unwrap_or(0);
        let fill = table.fills.get(index as usize);
        if fill.is_none() && index != 0 {
            return Err(refusal("fill is unavailable"));
        }
        fill_color(host, fill)?
    } else {
        let index = format
            .font_id
            .or_else(|| parent.and_then(|p| p.font_id))
            .unwrap_or(0);
        let font = table.fonts.get(index as usize);
        if font.is_none() && index != 0 {
            return Err(refusal("font is unavailable"));
        }
        font_color(host, font)?
    };
    if formats.rule_count() > 0 {
        let refused = formats.refused();
        let look = formats.look_in(host, at, context).unwrap_or_default();
        if formats.refused() != refused {
            return Err(refusal(
                "the conditional-format formula or its current inputs are unavailable",
            ));
        }
        if let Some(color) = if cell_color {
            look.fill
        } else {
            look.font_color
        } {
            actual = Some(match color {
                crate::LookColor::Rgb(rgb) => rgb,
                crate::LookColor::Indexed(index) => color_value(
                    host,
                    Some(&calc_doc_model::StyleColor {
                        indexed: Some(index.to_string()),
                        ..Default::default()
                    }),
                )?
                .ok_or_else(|| {
                    refusal("a conditional indexed colour cannot be resolved")
                })?,
            });
        }
    }
    Ok(actual)
}

fn color_value(
    host: &HostState,
    color: Option<&calc_doc_model::StyleColor>,
) -> Result<Option<String>, String> {
    match color {
        None => Ok(None),
        Some(c) if c.auto => Ok(None),
        Some(c) => host
            .resolved_style_color(c)
            .map(Some)
            .ok_or_else(|| refusal("stored colour cannot be resolved")),
    }
}
fn font_color(
    host: &HostState,
    font: Option<&calc_doc_model::Font>,
) -> Result<Option<String>, String> {
    // The automatic color, and the text color of the theme that a cell has before anybody colors it. Black that somebody
    // chose is a color of its own (Excel 16.0.20729).
    let color = font.and_then(|font| font.color.as_ref()).filter(|color| !(color.theme.as_deref() == Some("1") && color.tint.is_none()));
    color_value(host, color)
}
fn fill_color(
    host: &HostState,
    fill: Option<&calc_doc_model::Fill>,
) -> Result<Option<String>, String> {
    let Some(fill) = fill else {
        return Ok(None);
    };
    if fill.gradient.is_some() || !fill.other_children.is_empty() {
        return Err(refusal("colour filtering on this fill is not modelled"));
    }
    match fill.pattern_type.as_deref().unwrap_or("none") {
        "none" => Ok(None),
        "solid" => color_value(host, fill.fg_color.as_ref())?
            .map(Some)
            .ok_or_else(|| refusal("solid fill colour is unavailable")),
        _ => Err(refusal("colour filtering on pattern fills is not modelled")),
    }
}

/// A measured function's name as a file writes its call (`_xlfn.XMATCH`), from the catalogue.
fn file_call_name(id: calc_catalogue::FunctionId) -> String {
    calc_catalogue::file_call_name_by_id(id).expect("a function with a measured file form")
}

/// Whether a period filter compares only the date's own month or quarter (no clock).
fn is_clock_free_period(period: &str) -> bool {
    let number = |rest: &str, high: u8| rest.parse::<u8>().is_ok_and(|n| (1..=high).contains(&n));
    period.strip_prefix('Q').is_some_and(|r| number(r, 4))
        || period.strip_prefix('M').is_some_and(|r| number(r, 12))
}

/// The row test of a `dynamicFilter` date period over `cell`, on the clock's TODAY. Weeks run
/// Sunday to Saturday; a period test reads the whole-day part of the cell, so a time of day
/// on the day matches. Text and errors never match.
fn calendar_formula(cell: &str, period: &str) -> Result<String, String> {
    let today = "TODAY()";
    let day = format!("INT({cell})");
    let between = |from: String, to: String| format!("AND({day}>={from},{day}<{to})");
    let body = match period {
        "today" => format!("{day}={today}"),
        "yesterday" => format!("{day}={today}-1"),
        "tomorrow" => format!("{day}={today}+1"),
        "thisWeek" | "lastWeek" | "nextWeek" => {
            let shift = match period {
                "thisWeek" => 0,
                "lastWeek" => -7,
                _ => 7,
            };
            let start = format!("({today}-WEEKDAY({today})+1+({shift}))");
            between(start.clone(), format!("({start}+7)"))
        }
        "thisMonth" | "lastMonth" | "nextMonth" => {
            let k = match period {
                "thisMonth" => 0,
                "lastMonth" => -1,
                _ => 1,
            };
            between(
                format!("DATE(YEAR({today}),MONTH({today})+({k}),1)"),
                format!("DATE(YEAR({today}),MONTH({today})+({k})+1,1)"),
            )
        }
        "thisQuarter" | "lastQuarter" | "nextQuarter" => {
            let k = match period {
                "thisQuarter" => 0,
                "lastQuarter" => -3,
                _ => 3,
            };
            let start = format!("(3*INT((MONTH({today})-1)/3)+1+({k}))");
            between(
                format!("DATE(YEAR({today}),{start},1)"),
                format!("DATE(YEAR({today}),{start}+3,1)"),
            )
        }
        "thisYear" | "lastYear" | "nextYear" => {
            let k = match period {
                "thisYear" => 0,
                "lastYear" => -1,
                _ => 1,
            };
            between(
                format!("DATE(YEAR({today})+({k}),1,1)"),
                format!("DATE(YEAR({today})+({k})+1,1,1)"),
            )
        }
        "yearToDate" => format!("AND({day}>=DATE(YEAR({today}),1,1),{day}<={today})"),
        q if q.len() == 2 && q.starts_with('Q') && matches!(q.as_bytes()[1], b'1'..=b'4') => {
            format!("INT((MONTH({cell})-1)/3)+1={}", &q[1..])
        }
        m if m.starts_with('M') && m[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) => {
            format!("MONTH({cell})={}", &m[1..])
        }
        other => return Err(refusal(format!("does not know the date period {other:?}"))),
    };
    Ok(format!("IFERROR(AND(ISNUMBER({cell}),{body}),FALSE)"))
}

//! Copy a worksheet within its book (dc-e0v7r.1): one plan for the tab menu's Move or Copy and for
//! `Worksheet.Copy`. The plan inserts the new sheet and fills it in one batch, so one Undo removes the
//! whole copy and a refusal leaves the book as it was. Formulas keep their text: a reference without a
//! sheet name reads the copy. Sheet content the copy could not hold refuses the plan before anything
//! changes; it never leaves something out without saying so.
use crate::{CellEdit, HostState};
use calc_doc_model::value::{CellKey, GridArea, SheetId};
use calc_doc_model::{Axis, AxisFormatEdit, CellInput, ModelRoot, NameScope};
use std::sync::Arc;

/// The bead that owns sheet content a copy does not carry.
const OWNER: &str = "dc-oxh8w.43";
/// A sheet name has at most 31 UTF-16 code units.
const NAME_LIMIT: usize = 31;

/// A planned copy: the edits of one batch, and what the session holds beside the document.
#[derive(Clone, Debug)]
pub struct SheetCopy {
    source: SheetId,
    sheet: SheetId,
    name: String,
    edits: Vec<CellEdit>,
}

impl SheetCopy {
    /// The identity the new sheet gets when the plan is committed.
    pub fn sheet(&self) -> SheetId {
        self.sheet
    }
    /// The new sheet's name.
    pub fn name(&self) -> &str {
        &self.name
    }
    /// The batch: the insertion first, then what fills the sheet.
    pub fn edits(&self) -> &[CellEdit] {
        &self.edits
    }
}

/// Why a worksheet cannot be copied. Nothing has changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetCopyRefusal {
    /// The sheet holds something the copy would lose.
    NotModelled {
        /// What the sheet has, in words that follow "a sheet with".
        what: String,
        /// The bead that will carry it.
        owner: &'static str,
    },
    /// The workbook refuses the copy.
    Refused(String),
}

impl std::fmt::Display for SheetCopyRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SheetCopyRefusal::NotModelled { what, .. } => {
                write!(f, "This sheet cannot be copied yet: it has {what}. Nothing was changed.")
            }
            SheetCopyRefusal::Refused(why) => f.write_str(why),
        }
    }
}
impl std::error::Error for SheetCopyRefusal {}

fn refused(why: impl ToString) -> SheetCopyRefusal {
    SheetCopyRefusal::Refused(why.to_string())
}

/// Excel names the copy `<name> (n)`, n from 2 up past names in use, the base cut so the whole fits.
pub(crate) fn copy_name(model: &ModelRoot, source: &str) -> String {
    // A copy of "Sheet1 (2)" is "Sheet1 (3)": a trailing " (n)" is not part of the base (unmeasured: RUN-ON-WINDOWS).
    let source = match source.rfind(" (") {
        Some(at)
            if source.ends_with(')')
                && source[at + 2..source.len() - 1]
                    .chars()
                    .all(|c| c.is_ascii_digit())
                && source.len() - 1 > at + 2 =>
        {
            &source[..at]
        }
        _ => source,
    };
    (2u32..)
        .map(|n| {
            let suffix = format!(" ({n})");
            let room = NAME_LIMIT - suffix.encode_utf16().count();
            let mut base = String::new();
            for ch in source.chars() {
                if base.encode_utf16().count() + ch.len_utf16() > room {
                    break;
                }
                base.push(ch);
            }
            base + &suffix
        })
        .find(|name| {
            !model.sheets().iter().any(|s| {
                calc_value::workbook_names_equal(&s.name().text().to_string_lossy(), name)
            })
        })
        .expect("a free sheet name")
}

/// Refuses a sheet with content the copy cannot hold; else its local names and their addresses.
pub(crate) fn check_copyable(
    host: &HostState,
    source: SheetId,
) -> Result<Vec<(String, String)>, SheetCopyRefusal> {
    let refuse = |what: &str| {
        Err(SheetCopyRefusal::NotModelled { what: what.to_owned(), owner: OWNER })
    };
    let model = host.model();
    let defs = model.definitions();
    let Some(entry) = model.sheet_by_id(source) else {
        return Err(refused("The worksheet is unavailable"));
    };
    if entry.kind() == calc_doc_model::SheetKind::Chart {
        return refuse("a chart in place of cells");
    }
    if defs.charts(source).iter().any(|chart| crate::chart::file_held(host, &chart.part)) {
        return refuse("charts read from a file");
    }
    if !defs.shapes(source).is_empty() {
        return refuse("drawing objects");
    }
    if !defs.controls(source).is_empty() {
        return refuse("form controls");
    }
    if !defs.sparklines(source).is_empty() {
        return refuse("sparklines");
    }
    if defs.scenarios(source).is_some() {
        return refuse("scenarios");
    }
    if defs.pivots().tables().any(|table| table.area.sheet() == source) {
        return refuse("PivotTables");
    }
    if defs.data_tables().iter().any(|table| table.area().sheet() == source) {
        return refuse("data tables");
    }
    if defs.unloaded_cells().any(|(at, _)| at.sheet() == source) {
        return refuse("cells that could not be read");
    }
    let links = defs.review_links(source);
    if links.iter().any(|link| link.target.is_none() || link.location.is_some())
        || !links.is_empty()
            && host.loaded().check_sorted_links(model, source, links).is_err()
    {
        return refuse("hyperlinks with a subaddress or unread fields");
    }
    if defs.tables().iter().any(|t| t.sheet == source)
        || defs.auto_filter(source).is_some_and(|f| f.unsupported)
    {
        return refuse("tables or an AutoFilter the host does not model");
    }
    if defs.conditional_rules(source).iter().any(|rule| {
        calc_doc::conditional_rule(rule).map_or(true, |read| read.extension_id.is_some())
    }) {
        return refuse("conditional formats the host does not model");
    }
    if let Some(loaded) = host.loaded().sheet(source) {
        if loaded.is_macro_sheet() || loaded.preserved_kind().is_some() {
            return refuse("something other than worksheet cells");
        }
        if loaded.lotus_evaluation() {
            return refuse("transition formula evaluation");
        }
        if loaded.shapes().unread != 0 || loaded.charts().unread != 0 {
            return refuse("drawing objects");
        }
        if !loaded.review().unsupported.is_empty() {
            return refuse("notes or comments that could not be read");
        }
        if loaded.conditional_formats().iter().any(|format| format.unread_container) {
            return refuse("conditional formats the host does not model");
        }
        if loaded.geometry().outline_unsupported {
            return refuse("outline settings the host does not model");
        }
        if let Some(what) = host.loaded().sheet_content_outside_model(source) {
            return refuse(what);
        }
    }
    if host.protection_for_copy(source).is_err() {
        return refuse("protection with a password saved in the file");
    }
    let mut local_names = Vec::new();
    for name in defs.names().iter().filter(|n| n.scope == NameScope::Sheet(source)) {
        let Some(address) = fixed_local_address(host, source, name) else {
            return refuse("sheet-local names other than fixed cells on the same sheet");
        };
        local_names.push((name.name.clone(), address.to_owned()));
    }
    Ok(local_names)
}

/// `area` at the same place on `sheet`.
fn on_sheet(area: GridArea, sheet: SheetId) -> GridArea {
    let at = |at: CellKey| CellKey::new(sheet, at.row(), at.column()).expect("a cell of a sheet");
    GridArea::new(at(area.first()), at(area.last())).expect("both corners are on one sheet")
}

/// Plan a copy of `source` before the sheet `before`, or at the end.
pub(crate) fn prepare(
    session: &crate::HostSession,
    source: SheetId,
    before: Option<SheetId>,
) -> Result<SheetCopy, SheetCopyRefusal> {
    let host = session.host();
    let model = host.model();
    let defs = model.definitions();
    let local_names = check_copyable(host, source)?;
    let source_name = model
        .sheet_by_id(source)
        .expect("a checked worksheet")
        .name()
        .text()
        .to_string_lossy();
    let name = copy_name(model, &source_name);
    let (added, insert) = session
        .prepare_worksheet_insert_at(name.clone(), before)
        .map_err(refused)?;
    let mut edits = vec![insert];
    let moved = |at: CellKey| CellKey::new(added, at.row(), at.column()).expect("a cell of a sheet");

    styles(host, source, added, &mut edits);

    // Cells: a formula keeps its text, at the same place. A legacy array is entered once, over its area.
    for (at, input) in model.sheet_cells(source).into_iter().flatten() {
        let array = defs
            .array_containing(at)
            .filter(|array| array.kind() == calc_doc_model::ArrayKind::Legacy);
        edits.push(match (array, input) {
            (Some(array), CellInput::Formula(formula)) if array.anchor() == at => {
                CellEdit::SetArray {
                    array: calc_doc_model::ArrayFormula::new(
                        on_sheet(array.area(), added),
                        array.kind(),
                    ),
                    formula: formula.clone(),
                }
            }
            _ => CellEdit::Set { at: moved(at), input: input.clone() },
        });
    }
    // The original rich and phonetic text of cells, after the cells it belongs to.
    let texts = defs.text_sources();
    if texts.keys().any(|at| at.sheet() == source) {
        let mut next = texts.clone();
        next.extend(
            texts
                .iter()
                .filter(|(at, _)| at.sheet() == source)
                .map(|(at, text)| (moved(*at), text.clone())),
        );
        edits.push(CellEdit::TextSources(next));
    }
    crate::copy_metadata::copy_sheet_notes(host, source, added, &mut edits).map_err(refused)?;

    layout(host, source, added, &mut edits);

    let merges: Vec<GridArea> =
        host.merged_areas(source).into_iter().map(|area| on_sheet(area, added)).collect();
    if !merges.is_empty() {
        edits.push(CellEdit::Merges { sheet: added, areas: merges });
    }
    let mut validations = defs.validations(source).to_vec();
    if !validations.is_empty() {
        for rule in &mut validations {
            rule.authored_copy = rule.source.is_some();
        }
        edits.push(CellEdit::Validations { sheet: added, rules: validations });
    }
    let mut rules = defs.conditional_rules(source).to_vec();
    if !rules.is_empty() {
        for rule in &mut rules {
            for area in &mut rule.areas {
                *area = on_sheet(*area, added);
            }
        }
        edits.push(CellEdit::ConditionalRules { sheet: added, rules });
    }
    let setup = defs.page_setup(source);
    if setup != Default::default() {
        edits.push(CellEdit::PageSetup { sheet: added, setup });
    }
    if let Some(mut filter) = defs.auto_filter(source).cloned() {
        filter.area = on_sheet(filter.area, added);
        edits.push(CellEdit::AutoFilter { sheet: added, filter: Some(filter) });
    }
    if let Some(panes) = defs.frozen_panes(source) {
        edits.push(CellEdit::FrozenPanes { sheet: added, panes: Some(panes) });
    }
    if let Some(layout) = defs.pane_layout(source) {
        edits.push(CellEdit::PaneLayout { sheet: added, layout: Some(layout) });
    }
    let charts = defs.charts(source);
    if !charts.is_empty() {
        // A chart on the sheet reads the copy's cells: series formulas that name the source sheet name the copy.
        let mut parts: Vec<String> = defs
            .all_charts()
            .flat_map(|(_, held)| held.iter().map(|chart| chart.part.clone()))
            .collect();
        let charts = charts
            .iter()
            .map(|chart| {
                let mut chart = retarget_chart(chart.clone(), &source_name, &name);
                chart.part = host.loaded().available_part_name("charts/dnaChart", "xml", &parts);
                parts.push(chart.part.clone());
                chart
            })
            .collect();
        edits.push(CellEdit::Charts { sheet: added, charts });
    }
    let mut links = defs.review_links(source).to_vec();
    if !links.is_empty() {
        for link in &mut links {
            link.area = on_sheet(link.area, added);
            // The new worksheet needs its own hyperlink element and relationship.
            link.source = None;
        }
        edits.push(CellEdit::ReviewLinks { sheet: added, links });
    }
    let prefix = reference_prefix(&name);
    for (name, address) in local_names {
        edits.push(CellEdit::SetName {
            name,
            scope: NameScope::Sheet(added),
            formula: Some(format!("{prefix}{address}")),
        });
    }
    Ok(SheetCopy { source, sheet: added, name, edits })
}

/// Row and column formats become style runs; a cell with a format record keeps one of its own.
fn styles(host: &HostState, source: SheetId, added: SheetId, edits: &mut Vec<CellEdit>) {
    let (defaults, cells) = crate::format::sheet_format_records(host, source);
    let mut runs = defaults;
    runs.extend(host.styles().runs.iter().filter(|run| run.area.sheet() == source));
    if !runs.is_empty() {
        let mut table = (**host.styles()).clone();
        table.runs = calc_doc_model::StyleRuns::from_layers(table.runs.iter().chain(
            runs.into_iter().map(|run| calc_doc_model::StyleRun {
                area: on_sheet(run.area, added),
                format: run.format,
            }),
        ));
        edits.push(CellEdit::Styles(Arc::new(table)));
    }
    edits.extend(cells.into_iter().map(|at| CellEdit::SetFormat {
        at: CellKey::new(added, at.row(), at.column()).expect("a cell of a sheet"),
        format: Some(host.cell_style(at)),
    }));
}

/// Row heights, column widths, hidden bands and outlines.
fn layout(host: &HostState, source: SheetId, added: SheetId, edits: &mut Vec<CellEdit>) {
    let layouts = host.model().definitions().axis_layouts();
    // A new sheet has the workbook's ordinary column width. A width the source gives all its columns goes on
    // each column that states none.
    let width = host.loaded().sheet(source).and_then(|sheet| {
        let geometry = sheet.geometry();
        geometry.default_column_width.or_else(|| {
            geometry
                .base_column_width
                .filter(|base| *base != 8.0)
                .map(|base| {
                    let digit = host.default_digit_px();
                    crate::facts::default_column_pixels(base, digit) / digit
                })
        })
    });
    if let Some(width) = width {
        for column in 1..=Axis::Columns.size() {
            let held = layouts.get(source, Axis::Columns, column);
            if held.size().is_none()
                && let Some(format) = held.with_size(Some(width), true)
                && let Some(edit) = AxisFormatEdit::new(added, Axis::Columns, column, format)
            {
                edits.push(CellEdit::AxisFormat(edit));
            }
        }
    }
    for axis in [Axis::Rows, Axis::Columns] {
        for (index, format) in layouts.bands(source, axis) {
            if width.is_some() && axis == Axis::Columns && format.size().is_none() {
                continue;
            }
            if let Some(edit) = AxisFormatEdit::new(added, axis, index, format) {
                edits.push(CellEdit::AxisFormat(edit));
            }
        }
        if !layouts.summary_after(source, axis)
            && let Some(edit) = AxisFormatEdit::new(added, axis, 1, layouts.get(source, axis, 1))
        {
            edits.push(CellEdit::AxisFormat(edit.with_summary_after(false)));
        }
    }
    let height = layouts.default_row_height(source).or_else(|| {
        let height = host.loaded().sheet(source)?.geometry().default_row_height?;
        calc_doc_model::FiniteNumber::new(height)
            .filter(|_| height != host.default_font_row_points())
    });
    if let Some(height) = height {
        edits.push(CellEdit::DefaultRowHeight { sheet: added, height: Some(height) });
    }
}

/// Give the committed copy what its source holds beside the document: the window's display settings and the
/// sheet's protection.
pub(crate) fn finish(host: &mut HostState, copy: &SheetCopy) {
    if host.model().sheet_by_id(copy.sheet).is_none() {
        return;
    }
    host.copy_sheet_view(copy.source, copy.sheet);
    if let Ok(Some(protection)) = host.protection_for_copy(copy.source) {
        host.sheet_protection_saves.insert(copy.sheet, Some(protection));
    }
}

/// The address of a plain worksheet name for one fixed cell, as Excel copied in ww24, or for one fixed
/// rectangle (unmeasured: RUN-ON-WINDOWS).
fn fixed_local_address<'a>(
    host: &HostState,
    sheet: SheetId,
    name: &'a calc_doc_model::DefinedName,
) -> Option<&'a str> {
    if name.hidden || name.comment.is_some() || name.function || name.vb_procedure || name.xlm {
        return None;
    }
    let (_, address) = name.formula.rsplit_once('!')?;
    let fixed = |cell: &str| {
        cell.strip_prefix('$')
            .and_then(|cell| cell.split_once('$'))
            .is_some_and(|(column, row)| {
                !column.is_empty()
                    && !row.is_empty()
                    && column.bytes().all(|c| c.is_ascii_alphabetic())
                    && row.bytes().all(|c| c.is_ascii_digit())
            })
    };
    let (first, last) = address.split_once(':').unwrap_or((address, address));
    if !fixed(first) || !fixed(last) {
        return None;
    }
    let anchor = CellKey::new(sheet, 1, 1).ok()?;
    let crate::ReferenceTarget::Area(area) = host.resolve_reference_text(anchor, &name.formula)
    else {
        return None;
    };
    (area.sheet() == sheet).then_some(address)
}

/// A sheet name as a reference prefix: bare when it is a plain identifier, else quoted with doubled apostrophes.
fn reference_prefix(name: &str) -> String {
    let plain = name
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        && !name.chars().any(|c| c.is_ascii_digit());
    if plain {
        format!("{name}!")
    } else {
        format!("'{}'!", name.replace('\'', "''"))
    }
}

/// A chart whose series formulas that begin with the source sheet's name begin with the copy's.
fn retarget_chart(mut chart: calc_doc_model::Chart, from: &str, to: &str) -> calc_doc_model::Chart {
    let (quoted_from, bare_from, to) = (
        format!("'{}'!", from.replace('\'', "''")),
        format!("{from}!"),
        reference_prefix(to),
    );
    let swap = |formula: &mut Option<String>| {
        if let Some(text) = formula.as_mut() {
            let rest = text
                .strip_prefix(&quoted_from)
                .or_else(|| text.strip_prefix(&bare_from));
            if let Some(rest) = rest {
                *text = format!("{to}{rest}");
            }
        }
    };
    swap(&mut chart.title_formula);
    for plot in &mut chart.plots {
        for series in &mut plot.series {
            for data in [&mut series.name, &mut series.categories, &mut series.values]
                .into_iter()
                .flatten()
            {
                swap(&mut data.formula);
            }
        }
    }
    chart
}

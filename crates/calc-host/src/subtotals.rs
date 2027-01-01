//! Data > Subtotal.
//!
//! The list's first row holds its labels. At each change in one column a row is inserted whose SUBTOTAL formulas cover
//! the rows of that value, and one more row covers all of them; the rows are grouped so that the outline's levels show
//! the grand total, the subtotals, or everything. Microsoft's page "Insert subtotals in a list of data in a worksheet"
//! states this, and the choices of the dialog.

use crate::{CellEdit, HostSession, HostState};
use calc_doc_model::{Axis, AxisChange, AxisEdit, AxisFormatEdit, CellInput, CellText, FormulaText, PageBreak};
use calc_session_types::SubtotalFunction;
use calc_value::{CellKey, ExcelText, GridArea, MAX_ROWS};

/// The most groups one command makes. Each inserted row moves the cells below it.
const MOST_GROUPS: usize = 1000;

/// What the Subtotal dialog asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subtotals {
    /// The column whose changes end a group, counted from the list's first column.
    pub by: u32,
    /// What the inserted formulas work out.
    pub function: SubtotalFunction,
    /// The columns that get a formula, counted the same way.
    pub columns: Vec<u32>,
    /// Take the subtotals that are there out first.
    pub replace: bool,
    /// A page break after each group.
    pub page_breaks: bool,
    /// The summary rows stand below their rows; otherwise above them.
    pub below: bool,
}

/// The list `selected` stands for: one cell stands for the region around it.
fn list(host: &HostState, selected: GridArea) -> Result<GridArea, String> {
    let sheet = selected.sheet();
    let area = if selected.cell_count() == 1 {
        crate::current_region(host.model(), selected.first())
    } else {
        host.used_area(sheet).and_then(|used| used.intersection(selected)).ok_or("The selected cells are empty.")?
    };
    if area.row_count() < 2 {
        return Err("Select a list with a row of labels and at least one row of data.".into());
    }
    let definitions = host.model().definitions();
    if definitions.tables().iter().any(|table| table.sheet == sheet && table.area.intersection(area).is_some()) {
        return Err("Subtotals can't be added to a table. Convert the table to a range first.".into());
    }
    if host.protection_refuses(sheet, crate::ProtectedEdit::Sheet).unwrap_or(true) {
        return Err("The worksheet is protected.".into());
    }
    let rows = (area.first().row(), area.last().row());
    // Excel 16.0.20729 lets a macro.
    if !host.edited_by_a_program() && definitions.hidden_rows(sheet, rows.0, rows.1).any(|(_, why)| why == calc_doc_model::RowHidden::Filtered) {
        return Err("Clear the filter before adding or removing subtotals.".into());
    }
    Ok(area)
}

fn text(text: &str) -> ExcelText {
    ExcelText::from_utf16_code_units(text.encode_utf16().collect())
}

/// Whether the formula is one SUBTOTAL and nothing more. A row whose formula only uses one, as `=SUBTOTAL(9,B3)*2`, is a
/// row of data, which Excel keeps (Excel 16.0.20729, 1 January 2027).
fn is_summary(formula: &str) -> bool {
    let text = formula.trim_start_matches('=').trim();
    let Some(head) = text.get(.."SUBTOTAL(".len()).filter(|head| head.eq_ignore_ascii_case("SUBTOTAL(")) else { return false };
    let (mut open, mut quote) = (1, None);
    for (at, letter) in text[head.len()..].char_indices() {
        match letter {
            _ if quote == Some(letter) => quote = None,
            _ if quote.is_some() => {}
            '"' | '\'' => quote = Some(letter),
            '(' => open += 1,
            ')' => {
                open -= 1;
                if open == 0 {
                    return head.len() + at + 1 == text.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// The rows below the labels that hold a summary: a SUBTOTAL formula.
fn summaries(host: &HostState, area: GridArea) -> Vec<u32> {
    let mut rows: Vec<u32> = host
        .model()
        .cells(area)
        .into_iter()
        .flatten()
        .filter(|(at, input)| {
            at.row() > area.first().row()
                && matches!(input, CellInput::Formula(formula)
                    if is_summary(&formula.text().to_string_lossy()))
        })
        .map(|(at, _)| at.row())
        .collect();
    rows.sort_unstable();
    rows.dedup();
    rows
}

/// Takes the rows `gone` out, the lowest first, so that the ones above keep their places.
fn take_out(area: GridArea, gone: &[u32], edits: &mut Vec<AxisEdit>) -> Result<(), String> {
    let mut last = gone.len();
    while last > 0 {
        let mut first = last - 1;
        while first > 0 && gone[first - 1] + 1 == gone[first] {
            first -= 1;
        }
        edits.push(rows_edit(area, AxisChange::Delete, gone[first], (last - first) as u32)?);
        last = first;
    }
    Ok(())
}

fn rows_edit(area: GridArea, change: AxisChange, at: u32, count: u32) -> Result<AxisEdit, String> {
    AxisEdit::new(area.sheet(), Axis::Rows, change, at, count).map_err(|error| error.to_string())
}

/// A row as it was at `from`, at `to` with this outline level and nothing collapsed. A row that only the outline hid
/// is shown.
fn level(host: &HostState, area: GridArea, from: u32, to: u32, level: u8) -> AxisFormatEdit {
    let was = host.model().definitions().axis_layouts().get(area.sheet(), Axis::Rows, from);
    let shown = if was.outline_level() > 0 { was.with_hidden(false) } else { was };
    AxisFormatEdit::new(area.sheet(), Axis::Rows, to, shown.with_outline(level, 0).expect("a level Excel has"))
        .expect("a row of the worksheet")
}

/// The edits that take the subtotals of the list out again, with the grouping of its rows: none when it has none.
pub(crate) fn remove(session: &HostSession, selected: GridArea) -> Result<Vec<CellEdit>, String> {
    let host = session.host();
    let area = list(host, selected)?;
    let gone = summaries(host, area);
    if gone.is_empty() {
        return Ok(Vec::new());
    }
    let mut axis = Vec::new();
    take_out(area, &gone, &mut axis)?;
    let kept = (area.first().row() + 1..=area.last().row()).filter(|row| gone.binary_search(row).is_err());
    Ok(axis
        .into_iter()
        .map(CellEdit::Axis)
        .chain((area.first().row() + 1..).zip(kept).map(|(to, from)| CellEdit::AxisFormat(level(host, area, from, to, 0))))
        .collect())
}

/// The edits that give the list its subtotals.
pub(crate) fn prepare(session: &HostSession, selected: GridArea, asked: &Subtotals) -> Result<Vec<CellEdit>, String> {
    let host = session.host();
    let area = list(host, selected)?;
    let (sheet, width) = (area.sheet(), area.column_count());
    if asked.columns.is_empty() {
        return Err("Select at least one column to add a subtotal to.".into());
    }
    if asked.by >= width || asked.columns.iter().any(|column| *column >= width) {
        return Err("Every column must lie inside the list.".into());
    }
    if asked.columns.contains(&asked.by) {
        return Err("The column whose changes make the groups holds the names of the subtotals. Add the subtotals to another column.".into());
    }
    let gone = summaries(host, area);
    if !gone.is_empty() && !asked.replace {
        return Err("This list has subtotals. Subtotals inside subtotals can't be added yet, so choose Replace current subtotals.".into());
    }
    let heading = area.first().row();
    let kept: Vec<u32> = (heading + 1..=area.last().row()).filter(|row| gone.binary_search(row).is_err()).collect();
    let cell = |row: u32, column: u32| CellKey::new(sheet, row, area.first().column() + column).map_err(|error| error.to_string());
    let names = {
        let cells = kept.iter().map(|&row| cell(row, asked.by)).collect::<Result<_, _>>()?;
        let page = crate::project(host, &crate::ProjectionRequest { cells }).map_err(|error| error.to_string())?;
        page.cells().iter().map(|cell| crate::shown_text(host, cell)).collect::<Vec<_>>()
    };
    // Each group as its first and last row among the rows that stay.
    let mut groups: Vec<(u32, u32)> = Vec::new();
    for (index, name) in names.iter().enumerate() {
        match groups.last_mut() {
            Some(group) if names[group.0 as usize].to_lowercase() == name.to_lowercase() => group.1 = index as u32,
            _ => groups.push((index as u32, index as u32)),
        }
    }
    if groups.is_empty() {
        return Err("The list has no rows of data.".into());
    }
    if groups.len() > MOST_GROUPS {
        return Err(format!("This column changes {} times. Subtotals are added for at most {MOST_GROUPS} groups; sort the list by this column first.", groups.len()));
    }
    if area.last().row() as usize + groups.len() + 1 > MAX_ROWS as usize {
        return Err("The subtotals do not fit on the worksheet.".into());
    }

    let mut axis = Vec::new();
    take_out(area, &gone, &mut axis)?;
    let data = heading + 1;
    // The rows are inserted from the bottom up, so that the groups above keep their places.
    for (index, &(first, last)) in groups.iter().enumerate().rev() {
        let (at, grand) = if asked.below { (data + last + 1, index + 1 == groups.len()) } else { (data + first, index == 0) };
        axis.push(rows_edit(area, AxisChange::Insert, at, 1 + u32::from(grand))?);
    }

    let mut edits = Vec::new();
    let mut breaks = Vec::new();
    let mut first_level = true;
    let mut outline = |edit: AxisFormatEdit, edits: &mut Vec<CellEdit>| {
        edits.push(CellEdit::AxisFormat(if std::mem::take(&mut first_level) { edit.with_summary_after(asked.below) } else { edit }));
    };
    let mut labels = Vec::new();
    let mut summary = |row: u32, name: String, first: u32, last: u32, edits: &mut Vec<CellEdit>| -> Result<(), String> {
        let label = cell(row, asked.by)?;
        labels.push(label);
        edits.push(CellEdit::Set { at: label, input: CellInput::Text(CellText::new(text(&name)).ok_or("The name of a subtotal is too long for a cell.")?) });
        for &column in &asked.columns {
            let (from, to) = (crate::chart::cell_a1(cell(first, column)?), crate::chart::cell_a1(cell(last, column)?));
            let formula = format!("SUBTOTAL({},{from}:{to})", asked.function.code());
            edits.push(CellEdit::Set {
                at: cell(row, column)?,
                input: CellInput::Formula(FormulaText::new(text(&formula)).map_err(|error| error.to_string())?),
            });
        }
        Ok(())
    };
    let word = asked.function.word();
    let last_group = groups.len() - 1;
    for (index, &(first, last)) in groups.iter().enumerate() {
        // The summary rows above this group's rows push them down.
        let above = index as u32 + if asked.below { 0 } else { 2 };
        let (top, bottom) = (data + first + above, data + last + above);
        let row = if asked.below { bottom + 1 } else { top - 1 };
        summary(row, format!("{} {word}", names[first as usize]), top, bottom, &mut edits)?;
        outline(level(host, area, heading, row, 1), &mut edits);
        for offset in first..=last {
            outline(level(host, area, kept[offset as usize], data + offset + above, 2), &mut edits);
        }
        if asked.page_breaks && index < last_group {
            breaks.push(if asked.below { row } else { bottom });
        }
    }
    let end = data + groups[last_group].1 + groups.len() as u32;
    let (row, top, bottom) = if asked.below { (end + 1, data, end) } else { (data, data + 1, end + 1) };
    summary(row, format!("Grand {word}"), top, bottom, &mut edits)?;
    outline(level(host, area, heading, row, 0), &mut edits);

    if !breaks.is_empty() {
        let mut setup = host.model().definitions().page_setup(sheet);
        let moved = |id: u32| {
            axis.iter().try_fold(CellKey::new(sheet, id, 1).ok()?, |at, edit| calc_doc_model::moved_cell(*edit, at)).map(|at| at.row())
        };
        setup.row_breaks = setup.row_breaks.iter().filter_map(|held| Some(PageBreak { id: moved(held.id)?, ..*held })).collect();
        for id in breaks {
            if !setup.row_breaks.iter().any(|held| held.id == id) {
                setup.row_breaks.push(PageBreak { id, min: 0, max: 16_383, manual: true, pivot: false });
            }
        }
        setup.row_breaks.sort_by_key(|held| held.id);
        setup.validate()?;
        edits.push(CellEdit::PageSetup { sheet, setup });
    }
    let mut all: Vec<CellEdit> = axis.into_iter().map(CellEdit::Axis).chain(edits).collect();
    // The names are bold, on the format their rows have once they stand.
    let filled = session
        .for_staged_edits(host.model().clone())
        .preview_edits(&all)
        .map_err(|error| error.to_string())?;
    let labels: Vec<GridArea> = labels.into_iter().map(GridArea::cell).collect();
    let patch = crate::FormatPatch { bold: Some(true), ..Default::default() };
    all.extend(crate::prepare_format_cells(session.for_staged_edits(filled).host(), &labels, &patch, &Default::default())?);
    Ok(all)
}

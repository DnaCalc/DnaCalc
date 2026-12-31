//! Reset of an App's inputs: each cell gets the entry it had when the workbook was opened.

use crate::format::prepare_entry_groups;
use crate::{CellEdit, FormatPatch, HostState, ProtectedEdit};
use calc_doc_model::{AxisEdit, CellInput};
use calc_value::{CellKey, GridArea};

/// The edits that give the input cells `inputs` their opening entries, each with its cell. What the entries since then did
/// to the number format and to the apostrophe before a text is taken back too, or the next entry in the cell would read
/// otherwise. An input that calculates by now stays as it is.
pub fn reset_inputs(host: &HostState, inputs: &[CellKey]) -> Result<Vec<(CellKey, CellEdit)>, String> {
    let opening = host.loaded().model();
    let mut edits = Vec::new();
    let mut patches = Vec::new();
    for &at in inputs {
        if matches!(host.model().cell(at), Some(CellInput::Formula(_))) {
            continue;
        }
        let name = crate::chart::cell_a1(at);
        let original = host.source_at_open(at);
        let input = original.and_then(|at| opening.cell(at));
        if matches!(input, Some(CellInput::Formula(_)))
            || original.is_some_and(|at| opening.definitions().not_available(at, input.is_some()))
        {
            return Err(format!("{name} held a formula when the workbook was opened, so there is no entry to go back to"));
        }
        if original.is_some_and(|original| moved_by_a_sort(host, at, original, inputs)) {
            return Err(format!(
                "{name} is in another row since its table was sorted, so Reset would change the wrong row. Sort the table as it was, or change the cell in the worksheet"
            ));
        }
        edits.push((at, match input {
            Some(input) => CellEdit::Set { at, input: input.clone() },
            None => CellEdit::Clear { area: GridArea::cell(at) },
        }));
        let Some(original) = original else { continue };
        let style = crate::facts::imported_style(host.loaded().sheet(original.sheet()), &[] as &[AxisEdit], original);
        let formats = host.styles();
        let (code, quoted) = (host.style_number_format(formats, style), host.style_quote_prefix(style));
        let refused = host.editor() == crate::Editor::Person && host.protection_refuses(at.sheet(), ProtectedEdit::Format)?;
        let patch = FormatPatch {
            number_format: code.filter(|code| !refused && Some(*code) != host.number_format(at)).map(str::to_owned),
            quote_prefix: (quoted != host.quote_prefix(at)).then_some(quoted),
            ..FormatPatch::default()
        };
        if patch != FormatPatch::default() {
            patches.push((at, patch));
        }
    }
    if edits.is_empty() {
        return Err("Every input of this page calculates by now, so there is nothing to reset".into());
    }
    let areas: Vec<_> = patches.iter().map(|(at, _)| [GridArea::cell(*at)]).collect();
    let formats = prepare_entry_groups(host, areas.iter().map(|area| &area[..]).zip(patches.iter().map(|(_, patch)| patch)))?;
    let first = edits[0].0;
    edits.extend(formats.into_iter().map(|edit| (first, edit)));
    Ok(edits)
}

/// Whether the row of a table that had the input `at` when the workbook was opened (`original` then) stands elsewhere now:
/// the other entries of the row are different ones, and the opening ones are found together in another row.
fn moved_by_a_sort(host: &HostState, at: CellKey, original: CellKey, inputs: &[CellKey]) -> bool {
    let Some(table) = host.model().definitions().tables().iter().find(|table| table.area.contains(at)) else { return false };
    let opening = host.loaded().model();
    let columns = table.area.first().column()..=table.area.last().column();
    let entries: Vec<(u32, &CellInput)> = columns.filter_map(|column| {
        let beside = CellKey::new(at.sheet(), at.row(), column).ok()?;
        if inputs.contains(&beside) {
            return None;
        }
        let held = opening.cell(CellKey::new(original.sheet(), original.row(), host.source_at_open(beside)?.column()).ok()?)?;
        (!matches!(held, CellInput::Formula(_))).then_some((column, held))
    }).collect();
    let holds = |row: u32| entries.iter().all(|(column, input)| {
        CellKey::new(at.sheet(), row, *column).ok().and_then(|at| host.model().cell(at)) == Some(*input)
    });
    let rows = table.area.first().row() + table.header_rows..=table.area.last().row() - table.totals_rows;
    !entries.is_empty() && !holds(at.row()) && rows.into_iter().any(holds)
}

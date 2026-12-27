//! Insert > Checkbox: cells that show their TRUE or FALSE as a checkbox. It is part of the cell's format, and the cell
//! holds an ordinary logical value (MS-XLSX 2.3.9.4).
//!
//! Microsoft's announcement "Introducing Checkboxes in Excel" gives what the keys do: Space ticks and clears the
//! selected checkboxes; Delete clears those that are ticked, and takes the checkboxes away when none is.

use crate::{CellEdit, FormatPatch, HostState, ProtectedEdit};
use calc_doc_model::CellInput;
use calc_value::{CellKey, GridArea};
use std::collections::BTreeSet;

/// As many cells as one change gives a value.
const LIMIT: u64 = 100_000;

/// What to do with the checkboxes of a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckboxChange {
    /// Give the cells checkboxes. An empty cell becomes FALSE, and any other keeps its value.
    Insert,
    /// Take the checkboxes away and leave the values.
    Remove,
    /// Tick the checkboxes of the range, or clear them.
    Set(bool),
}

fn too_many() -> String {
    "Select fewer cells for checkboxes.".to_owned()
}

/// The parts of `areas` whose format has a checkbox.
fn parts(host: &HostState, areas: &[GridArea]) -> Result<Vec<GridArea>, String> {
    let mut parts = Vec::new();
    for &area in areas {
        let regions = crate::format_regions(host, area)?;
        parts.extend(regions.into_iter().filter(|run| host.style_checkbox(run.format)).map(|run| run.area));
    }
    Ok(parts)
}

/// The cells of `areas`, each once.
fn cells(areas: &[GridArea]) -> Result<BTreeSet<CellKey>, String> {
    if areas.iter().map(|area| area.cell_count()).sum::<u64>() > LIMIT {
        return Err(too_many());
    }
    let of = |area: &GridArea| {
        let (first, last) = (area.first(), area.last());
        (first.row()..=last.row()).flat_map(move |row| {
            (first.column()..=last.column()).filter_map(move |column| CellKey::new(first.sheet(), row, column).ok())
        })
    };
    Ok(areas.iter().flat_map(of).collect())
}

/// Whether nothing stands in the cell, and it is not covered by a merged area.
fn is_free(host: &HostState, at: CellKey) -> bool {
    let definitions = host.model().definitions();
    host.model().cell(at).is_none()
        && host.spill_owner(at).is_none()
        && definitions.array_containing(at).is_none()
        && !definitions.pivots().contains(at)
        && !host.merged_areas(at.sheet()).iter().any(|merge| merge.contains(at) && merge.first() != at)
}

/// The edits that make `change` in `areas`. The caller has checked that the cells may be edited.
pub fn prepare_checkboxes(host: &HostState, areas: &[GridArea], change: CheckboxChange) -> Result<Vec<CellEdit>, String> {
    let set = |at, on| CellEdit::Set { at, input: CellInput::Logical(on) };
    match change {
        CheckboxChange::Insert => {
            let free = cells(areas)?.into_iter().filter(|at| is_free(host, *at)).map(|at| set(at, false));
            let patch = FormatPatch { checkbox: Some(true), ..FormatPatch::default() };
            let mut edits = crate::format::prepare_groups(host, [(areas, &patch)])?;
            edits.extend(free);
            Ok(edits)
        }
        CheckboxChange::Remove => {
            let patch = FormatPatch { checkbox: Some(false), ..FormatPatch::default() };
            crate::format::prepare_groups(host, [(areas, &patch)])
        }
        CheckboxChange::Set(on) => {
            let holds = |at: &CellKey| match host.model().cell(*at) {
                Some(CellInput::Logical(held)) => *held != on,
                Some(_) => false,
                None => is_free(host, *at),
            };
            Ok(cells(&parts(host, areas)?)?.into_iter().filter(holds).map(|at| set(at, on)).collect())
        }
    }
}

/// What the Delete key does in `areas`, or `None` where they have no checkbox and it clears them as always.
pub fn prepare_delete_checkboxes(host: &HostState, areas: &[GridArea]) -> Result<Option<Vec<CellEdit>>, String> {
    let parts = parts(host, areas)?;
    if parts.is_empty() {
        return Ok(None);
    }
    let mut edits: Vec<_> = areas.iter().map(|&area| CellEdit::Clear { area }).collect();
    let held: Vec<_> = parts
        .iter()
        .filter_map(|part| host.model().cells(*part))
        .flatten()
        .filter_map(|(at, input)| match input {
            CellInput::Logical(on) => Some((at, *on)),
            _ => None,
        })
        .collect();
    if held.iter().any(|(_, on)| *on) {
        edits.extend(held.into_iter().map(|(at, _)| CellEdit::Set { at, input: CellInput::Logical(false) }));
    } else if !host.protection_refuses(parts[0].sheet(), ProtectedEdit::Format)? {
        let patch = FormatPatch { checkbox: Some(false), ..FormatPatch::default() };
        edits.extend(crate::format::prepare_groups(host, [(parts.as_slice(), &patch)])?);
    }
    Ok(Some(edits))
}

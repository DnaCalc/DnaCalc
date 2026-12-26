//! Authored notebook layout and AutoFit preflight shared by every front end.
//! Extracted from DNA Calc server preparation; notebook layout retains the DnaTreeCalc
//! bf6dfd7 `src/dnacalc-stage-notebook/src/{lib.rs,model.rs}` port recorded there.
use crate::{CellEdit, HostState, PlacementId, SkinIntent};
use calc_value::{CellKey, GridArea};
/// Maximum occupied-cell workload accepted by [`autofit_cells`].
pub const AUTOFIT_CELLS: usize = 10_000;
/// How many occupied cells of columns are fitted at once: only their longest texts are measured.
pub const AUTOFIT_COLUMN_CELLS: usize = 2_000_000;

/// Check that the target's worksheet exists and allows ordinary cell edits.
pub fn can_edit(host: &HostState, at: CellKey) -> Result<(), String> {
    if host.model().sheet_by_id(at.sheet()).is_none() {
        return Err("The worksheet is unavailable".into());
    }
    if host.loaded().sheet(at.sheet()).is_some_and(|s| s.is_macro_sheet())
        || host.sheet_edit_refused(at.sheet())
    {
        return Err("Editing protected or macro worksheets is unavailable".into());
    }
    Ok(())
}

impl HostState {
    /// Whether Excel content protection currently applies to this worksheet ([`HostState::sheet_protection`]).
    pub fn sheet_contents_protected(&self, sheet: calc_value::SheetId) -> bool {
        self.sheet_protection(sheet).is_some()
    }

    /// The effective Excel cell style's Locked property.
    pub fn style_is_locked(&self, style: u32) -> bool {
        crate::automation::style_locked(self, style)
    }

    /// The effective Excel cell style's Hidden property for formulas.
    pub fn style_formula_is_hidden(&self, style: u32) -> bool {
        crate::automation::style_formula_hidden(self, style)
    }
}

/// Prepare an intent to append a prose or calculation link to the notebook.
/// With `text`, the intent also enters content into a single empty cell.
pub fn prepare_notebook_link(
    host: &HostState,
    target: GridArea,
    prose: bool,
    text: Option<String>,
) -> Result<SkinIntent, String> {
    use crate::{BlockId, BlockKind, PlacementId, SkinLayoutEdit, Spot, ViewKind};
    if text.is_some() {
        can_edit(host, target.first())?;
    }
    let layout = host.model().layout();
    if text.is_some()
        && (target.first() != target.last()
            || host
                .occupied_areas(target.sheet())
                .iter()
                .any(|area| area.contains(target.first())))
    {
        return Err(
            "Insert into one empty cell, or link existing cells without replacing their contents"
                .into(),
        );
    }
    let kind = if prose {
        BlockKind::Prose
    } else {
        BlockKind::Calculation
    };
    if prose
        && host
            .model()
            .cells(target)
            .into_iter()
            .flatten()
            .any(|(_, c)| matches!(c, crate::CellInput::Formula(_)))
    {
        return Err("Prose uses visible worksheet text; a formula is a calculation block".into());
    }
    if prose
        && host.occupied_areas(target.sheet()).iter().any(|a| {
            a.first() != a.last()
                && a.first().row() <= target.last().row()
                && a.last().row() >= target.first().row()
                && a.first().column() <= target.last().column()
                && a.last().column() >= target.first().column()
        })
    {
        return Err("Prose links use worksheet text, not array values".into());
    }
    let entry = text.map(|text| if prose { format!("'{text}") } else { text });
    let mut edits = Vec::new();
    let block = if let Some(block) = layout
        .blocks()
        .iter()
        .find(|b| b.anchor() == Some(target) && b.kind() == kind)
    {
        block.id()
    } else {
        let id = BlockId::new(
            layout
                .blocks()
                .iter()
                .map(|b| b.id().get())
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or("Block identity space exhausted")?,
        )
        .ok_or("Block identity space exhausted")?;
        edits.push(CellEdit::Layout(SkinLayoutEdit::CreateBlock {
            block: id,
            kind,
            anchor: target,
        }));
        id
    };
    let id = PlacementId::new(
        ViewKind::ALL
            .iter()
            .flat_map(|v| layout.view(*v))
            .map(|p| p.id().get())
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or("Placement identity space exhausted")?,
    )
    .ok_or("Placement identity space exhausted")?;
    let position = std::num::NonZeroU32::new(
        u32::try_from(layout.view(ViewKind::Notebook).len() + 1)
            .map_err(|_| "Too many notebook links")?,
    )
    .ok_or("Notebook position is zero")?;
    edits.push(CellEdit::Layout(SkinLayoutEdit::AddPlacement {
        placement: id,
        block,
        spot: Spot::Notebook { position },
    }));
    if let Some(text) = entry {
        let layout = edits
            .into_iter()
            .filter_map(|e| {
                if let CellEdit::Layout(layout) = e {
                    Some(layout)
                } else {
                    None
                }
            })
            .collect();
        Ok(SkinIntent::EnterCellAndLayout {
            at: target.first(),
            text,
            layout,
        })
    } else {
        Ok(SkinIntent::Edit { edits })
    }
}

/// Prepare a notebook placement edit. Negative and positive directions move
/// toward the previous and next link on the same sheet. Zero removes the link.
/// Returns `Ok(None)` when there is no peer in the requested direction.
pub fn prepare_notebook_order(
    host: &HostState,
    id: PlacementId,
    direction: i8,
) -> Result<Option<SkinIntent>, String> {
    use crate::{SkinLayoutEdit, Spot, ViewKind};
    let layout = host.model().layout();
    let list = layout.view(ViewKind::Notebook);
    let index = list
        .iter()
        .position(|p| p.id() == id)
        .ok_or("Notebook link no longer exists")?;
    let mut edits = Vec::new();
    if direction == 0 {
        let block = list[index].block();
        edits.push(CellEdit::Layout(SkinLayoutEdit::RemovePlacement {
            placement: id,
        }));
        if ViewKind::ALL
            .iter()
            .flat_map(|v| layout.view(*v))
            .filter(|p| p.block() == block)
            .count()
            == 1
        {
            edits.push(CellEdit::Layout(SkinLayoutEdit::RemoveBlock { block }));
        }
    } else {
        let sheet = layout
            .block(list[index].block())
            .and_then(|b| b.anchor())
            .map(|a| a.sheet());
        let peer = if direction < 0 {
            (0..index).rev().find(|i| {
                layout
                    .block(list[*i].block())
                    .and_then(|b| b.anchor())
                    .map(|a| a.sheet())
                    == sheet
            })
        } else {
            (index + 1..list.len()).find(|i| {
                layout
                    .block(list[*i].block())
                    .and_then(|b| b.anchor())
                    .map(|a| a.sheet())
                    == sheet
            })
        };
        let Some(peer) = peer else {
            return Ok(None);
        };
        edits.push(CellEdit::Layout(SkinLayoutEdit::MovePlacement {
            placement: id,
            spot: Spot::Notebook {
                position: std::num::NonZeroU32::new(peer as u32 + 1).unwrap(),
            },
        }));
    }
    Ok(Some(SkinIntent::Edit { edits }))
}
/// Collect distinct occupied cells accepted by `visible` for AutoFit measurement.
/// Merged cells count as [`merge_counts`] says. Returns an error for an unavailable or protected sheet,
/// or an occupied-cell workload beyond [`AUTOFIT_CELLS`].
pub fn autofit_cells(
    host: &HostState,
    target: GridArea,
    visible: impl Fn(CellKey) -> bool,
) -> Result<Vec<CellKey>, String> {
    autofit_band_cells(host, target, true, &[], visible)
}

/// Collect AutoFit samples from ordered, disjoint row or column bands within
/// the target. An empty band list requests the entire rectangle.
pub fn autofit_band_cells(
    host: &HostState,
    target: GridArea,
    rows: bool,
    bands: &[(u32, u32)],
    visible: impl Fn(CellKey) -> bool,
) -> Result<Vec<CellKey>, String> {
    if host.sheet_edit_refused(target.sheet()) {
        return Err("Fitting a protected sheet is unavailable here".to_owned());
    }
    selected_samples(host, target, rows, bands, visible)
}

/// Collect samples after the caller has checked its axis-specific protection rule.
pub(crate) fn autofit_samples(
    host: &HostState,
    target: GridArea,
    rows: bool,
    visible: impl Fn(CellKey) -> bool,
) -> Result<Vec<CellKey>, String> {
    selected_samples(host, target, rows, &[], visible)
}

/// Whether AutoFit measures the merged cells `merge` at its cell `at`: only their first cell counts, and only when they
/// lie within the one row or column that is fitted (Excel 16.0.20625, dc-l3q7i).
pub fn merge_counts(merge: GridArea, at: CellKey, rows: bool) -> bool {
    merge.first() == at
        && if rows { merge.last().row() == at.row() } else { merge.last().column() == at.column() }
}

fn selected_samples(
    host: &HostState,
    target: GridArea,
    rows: bool,
    bands: &[(u32, u32)],
    visible: impl Fn(CellKey) -> bool,
) -> Result<Vec<CellKey>, String> {
    if host.model().sheet_by_id(target.sheet()).is_none() {
        return Err("The sheet is unavailable".to_owned());
    }
    // Clip each occupied or merged rectangle to the selected bands before
    // checking it. Scan the sheet once and share one limit across the selection.
    let axis = |at: CellKey| if rows { at.row() } else { at.column() };
    let extent = (axis(target.first()), axis(target.last()));
    let bands = if bands.is_empty() { std::slice::from_ref(&extent) } else { bands };
    if bands.iter().any(|&(first, last)| first < extent.0 || first > last || last > extent.1)
        || bands.windows(2).any(|pair| pair[0].1 >= pair[1].0)
    {
        return Err("Choose ordered, non-overlapping bands within the AutoFit range".into());
    }
    let selected = |area: GridArea| {
        let start = axis(area.first());
        let end = axis(area.last());
        let i = bands.partition_point(|&(_, last)| last < start);
        bands[i..].iter().take_while(move |&&(first, _)| first <= end)
            .map(move |&(first, last)| (first.max(start), last.min(end)))
    };
    let merges = host.merged_areas(target.sheet());
    let measured = |at: CellKey| merges.iter().find(|merge| merge.contains(at)).is_none_or(|merge| merge_counts(*merge, at, rows));
    let most = if rows { AUTOFIT_CELLS } else { AUTOFIT_COLUMN_CELLS };
    let mut keys = std::collections::BTreeSet::new();
    for occupied in host.occupied_areas(target.sheet()) {
        let Some(area) = occupied.intersection(target) else { continue };
        let mut workload = 0;
        for (first, last) in selected(area) {
            let (top, left, bottom, right) = if rows {
                (first, area.first().column(), last, area.last().column())
            } else {
                (area.first().row(), first, area.last().row(), last)
            };
            workload += u64::from(bottom - top + 1) * u64::from(right - left + 1);
            if workload > most as u64 {
                return Err(format!("Fit at most {most} occupied cells at once"));
            }
            for row in top..=bottom {
                for column in left..=right {
                    let at = CellKey::new(target.sheet(), row, column).unwrap();
                    if visible(at) && measured(at) {
                        keys.insert(at);
                        if keys.len() > most {
                            return Err(format!("Fit at most {most} occupied cells at once"));
                        }
                    }
                }
            }
        }
    }
    Ok(keys.into_iter().collect())
}

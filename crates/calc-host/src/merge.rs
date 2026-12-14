//! Merge and unmerge cells (Excel's Merge Cells command and `Range.Merge`, `UnMerge`,
//! `MergeCells`): the authored merged-area set of a worksheet, replaced as a whole (dc-oc78o).
use crate::{CellEdit, HostState};
use calc_value::{CellKey, GridArea};

fn meets(a: GridArea, b: GridArea) -> bool {
    a.first().row() <= b.last().row()
        && a.last().row() >= b.first().row()
        && a.first().column() <= b.last().column()
        && a.last().column() >= b.first().column()
}

fn area(sheet: calc_value::SheetId, top: u32, left: u32, bottom: u32, right: u32) -> GridArea {
    GridArea::new(
        CellKey::new(sheet, top, left).expect("a cell"),
        CellKey::new(sheet, bottom, right).expect("a cell"),
    )
    .expect("an area")
}

fn one_sheet(host: &HostState, areas: &[GridArea]) -> Result<calc_value::SheetId, String> {
    let [first, rest @ ..] = areas else {
        return Err("Select cells to merge".into());
    };
    let sheet = first.sheet();
    if rest.iter().any(|a| a.sheet() != sheet) {
        return Err("Merge cells on one worksheet".into());
    }
    crate::can_edit(host, first.first())?;
    Ok(sheet)
}

fn finish(sheet: calc_value::SheetId, mut merges: Vec<GridArea>) -> CellEdit {
    merges.sort_by_key(|a| (a.first().row(), a.first().column()));
    CellEdit::Merges {
        sheet,
        areas: merges,
    }
}

/// Merge each area into one cell holding the upper-left value; with `across`, each row of an
/// area separately. An ordinary single-area merge absorbs existing merges that intersect it.
pub(crate) fn prepare_merge(
    host: &HostState,
    areas: &[GridArea],
    across: bool,
) -> Result<Vec<CellEdit>, String> {
    let sheet = one_sheet(host, areas)?;
    let mut rects = Vec::new();
    for a in areas {
        let (t, l, b, r) = (
            a.first().row(),
            a.first().column(),
            a.last().row(),
            a.last().column(),
        );
        if across {
            rects.extend((t..=b).map(|row| area(sheet, row, l, row, r)));
        } else {
            rects.push(*a);
        }
    }
    rects.retain(|r| r.first() != r.last());
    if rects.is_empty() {
        return Ok(Vec::new());
    }
    let mut merges = host.merged_areas(sheet);
    if !across && let [rect] = rects.as_mut_slice() {
        // Excel expands an overlapping merge to include the existing rectangle (ww23).
        *rect = calc_session_types::grid::expand_for_merges(*rect, merges.iter().copied());
    }
    merges.retain(|existing| !rects.iter().any(|rect| meets(*existing, *rect)));
    let definitions = host.model().definitions();
    for rect in &rects {
        if definitions.arrays_meeting(*rect).next().is_some() {
            return Err("Cannot merge part of an array formula".into());
        }
        if definitions
            .tables()
            .iter()
            .any(|t| t.sheet == sheet && meets(t.area, *rect))
        {
            return Err("Cannot merge cells of a table".into());
        }
    }
    let mut edits = Vec::new();
    for rect in &rects {
        let (t, l, b, r) = (
            rect.first().row(),
            rect.first().column(),
            rect.last().row(),
            rect.last().column(),
        );
        if r > l {
            edits.push(CellEdit::Clear {
                area: area(sheet, t, l + 1, t, r),
            });
        }
        if b > t {
            edits.push(CellEdit::Clear {
                area: area(sheet, t + 1, l, b, r),
            });
        }
    }
    merges.extend(rects);
    edits.push(finish(sheet, merges));
    Ok(edits)
}

/// Whether merging the areas would clear a value outside the cell each merged area keeps, so that
/// Excel's Merge commands ask first (dc-971p.73). With `across`, each row keeps its first cell.
/// A merge the workbook would refuse discards nothing.
pub fn merge_discards(host: &HostState, areas: &[GridArea], across: bool) -> bool {
    let Ok(edits) = prepare_merge(host, areas, across) else {
        return false;
    };
    let cleared: Vec<GridArea> = edits
        .iter()
        .filter_map(|edit| match edit {
            CellEdit::Clear { area } => Some(*area),
            _ => None,
        })
        .collect();
    !cleared.is_empty()
        && host
            .input_cells(cleared[0].sheet())
            .into_iter()
            .any(|at| cleared.iter().any(|area| area.contains(at)))
}

/// Unmerge every merged area that meets an area.
pub(crate) fn prepare_unmerge(
    host: &HostState,
    areas: &[GridArea],
) -> Result<Vec<CellEdit>, String> {
    let sheet = one_sheet(host, areas)?;
    let mut merges = host.merged_areas(sheet);
    let before = merges.len();
    merges.retain(|m| !areas.iter().any(|a| meets(*m, *a)));
    if merges.len() == before {
        return Ok(Vec::new());
    }
    Ok(vec![finish(sheet, merges)])
}

impl HostState {
    /// Drag a worksheet selection as a whole. Capture the merge rectangles
    /// and cells at the same revision and commit both in the paste history item.
    pub fn prepare_range_drag(
        &self,
        from: GridArea,
        to: GridArea,
        cut: bool,
    ) -> Result<crate::PastePlan, String> {
        if from == to
            || from.row_count() != to.row_count()
            || from.column_count() != to.column_count()
        {
            return Err("Choose a different position for the whole range".into());
        }
        let snapshot = crate::CopySnapshot::capture(self, from).map_err(|e| e.to_string())?;
        let source = crate::PasteSource::Snapshot {
            snapshot: &snapshot,
            cut,
        };
        let mut plan = crate::prepare_paste(self, source, to, crate::PasteMode::All)?;
        let same_sheet = from.sheet() == to.sheet();
        let mut original = self.merged_areas(from.sheet());
        let mut moved = Vec::new();
        for &rect in &original {
            if !meets(from, rect) {
                continue;
            }
            if !from.contains(rect.first()) || !from.contains(rect.last()) {
                return Err("Select the entire merged cell before dragging it".into());
            }
            let shift = |cell: calc_value::CellKey| {
                let row = to.first().row() + (cell.row() - from.first().row());
                let col = to.first().column() + (cell.column() - from.first().column());
                calc_value::CellKey::new(to.sheet(), row, col).expect("inside destination")
            };
            let target = GridArea::new(shift(rect.first()), shift(rect.last())).expect("one sheet");
            if self
                .model()
                .definitions()
                .tables()
                .iter()
                .any(|t| t.area.intersection(target).is_some())
            {
                return Err("Cannot merge cells of a table".into());
            }
            moved.push(target);
        }
        // A move may overlap its old location. Remove those rectangles
        // before checking whether the drop would split a different merge.
        if cut && !moved.is_empty() {
            original.retain(|rect| !meets(from, *rect));
        }
        let mut destination = if same_sheet {
            original
        } else {
            if cut && !moved.is_empty() {
                plan.edits_mut().push(finish(from.sheet(), original));
            }
            self.merged_areas(to.sheet())
        };
        let before = destination.len();
        for &rect in &destination {
            if meets(to, rect) && (!to.contains(rect.first()) || !to.contains(rect.last())) {
                return Err("The destination covers only part of a merged cell".into());
            }
        }
        destination.retain(|rect| !meets(to, *rect));
        if !moved.is_empty() || destination.len() != before {
            destination.extend(moved);
            plan.edits_mut().push(finish(to.sheet(), destination));
        }
        Ok(plan)
    }
}

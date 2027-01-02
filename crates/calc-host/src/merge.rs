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
        // A dynamic array may be merged over, which blocks its spill (dc-7f5dt).
        if definitions.arrays_meeting(*rect).any(|array| array.kind() == calc_doc_model::ArrayKind::Legacy) {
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

/// The merged cells of a table entered over `block`, which has no value in a cell they cover.
/// Merged cells that were inside the block go; one that reaches out of it refuses the table.
pub fn prepare_block_merges(
    host: &HostState,
    block: GridArea,
    rects: Vec<GridArea>,
) -> Result<Vec<CellEdit>, String> {
    let sheet = block.sheet();
    let inside = |area: &GridArea| block.contains(area.first()) && block.contains(area.last());
    if !rects.iter().all(inside) || (1..rects.len()).any(|i| rects[..i].iter().any(|rect| meets(*rect, rects[i]))) {
        return Err("The merged cells of the table overlap or leave it".into());
    }
    let definitions = host.model().definitions();
    if rects.iter().any(|rect| definitions.arrays_meeting(*rect).any(|array| meets(host.array_extent(array), *rect))) {
        return Err("Cannot merge part of an array formula".into());
    }
    if definitions.tables().iter().any(|t| t.sheet == sheet && rects.iter().any(|rect| meets(t.area, *rect))) {
        return Err("Cannot merge cells of a table".into());
    }
    let mut merges = host.merged_areas(sheet);
    if merges.iter().any(|existing| meets(*existing, block) && !inside(existing)) {
        return Err("The table would cover part of a merged cell".into());
    }
    merges.retain(|existing| !meets(*existing, block));
    merges.extend(rects.into_iter().filter(|rect| rect.first() != rect.last()));
    Ok(vec![finish(sheet, merges)])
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
        self.prepare_range_transfer(&snapshot, to, cut, false, crate::PasteMode::All)
    }

    /// Paste complete worksheet cells, including the rectangles from the copy revision.
    /// The paste planner verifies the destination shape and any cut before mapping tiles.
    pub fn prepare_range_transfer(
        &self,
        snapshot: &crate::CopySnapshot,
        to: GridArea,
        cut: bool,
        transpose: bool,
        mode: crate::PasteMode,
    ) -> Result<crate::PastePlan, String> {
        let source = crate::PasteSource::Snapshot { snapshot, cut };
        let mut plan = crate::prepare_paste_oriented(self, source, to, mode, transpose)?;
        // No Borders and All Merging Conditional Formats change how
        // styles are copied, but still transfer the entire cell.
        // Formats alone merge cells as well, and the cells under them keep what they hold.
        if !matches!(mode.base(), crate::PasteMode::All | crate::PasteMode::Formats) {
            return Ok(plan);
        }
        let to = plan.target();
        let shape = snapshot.shape();
        let from = shape.compact();
        // Worksheets of two workbooks can have the same identity.
        let own = snapshot.is_of(self);
        let cut = cut && own;
        let same_sheet = own && from.sheet() == to.sheet();
        let mut original = if same_sheet || cut { self.merged_areas(from.sheet()) } else { Vec::new() };
        // An ordinary paste of one row to several leaves the rows that a filter hides as they are.
        let hidden = if !cut && !transpose && crate::paste::leaves_hidden_rows(mode, snapshot.named_area()) { crate::paste::rows_left_out(self, to) } else { Default::default() };
        let stays = |rect: GridArea| (rect.first().row()..=rect.last().row()).all(|row| hidden.contains(&row));
        let mut moved = Vec::new();
        let (height, width) = if transpose {
            (from.column_count(), from.row_count())
        } else {
            shape.size()
        };
        // Map each rectangle separately. Adjacent copies remain distinct
        // merged cells even when they share an entire edge.
        for &rect in &snapshot.merges {
            // Of a merged area that is copied in part, the cells copied are merged; one cell stays a cell
            // (Excel 16.0.20729). It can't be cut in part.
            let packed = shape.project(rect);
            if cut && packed.is_none_or(|packed| packed.cell_count() != rect.cell_count()) {
                return Err(crate::tables::says::TEARS_A_MERGE.into());
            }
            let Some(packed) = packed.filter(|packed| packed.cell_count() > 1) else { continue };
            for row in (to.first().row()..=to.last().row()).step_by(height as usize).filter(|row| !hidden.contains(row)) {
                for col in (to.first().column()..=to.last().column()).step_by(width as usize) {
                    let tile = CellKey::new(to.sheet(), row, col).expect("inside destination");
                    let target = crate::copy_metadata::map_area(packed, from, tile, transpose);
                    if self.model().definitions().tables().iter().any(|t| t.area.intersection(target).is_some()) {
                        return Err("Cannot merge cells of a table".into());
                    }
                    moved.push(target);
                }
            }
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
                return Err(crate::tables::says::TEARS_A_MERGE.into());
            }
        }
        destination.retain(|rect| !meets(to, *rect) || stays(*rect));
        if !moved.is_empty() || destination.len() != before {
            destination.extend(moved);
            plan.edits_mut().push(finish(to.sheet(), destination));
        }
        Ok(plan)
    }
}

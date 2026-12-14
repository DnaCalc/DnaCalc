//! A committed tile mirror with one bounded, invisible staging transaction.
use crate::{
    projection::{Cell, Geometry},
    tiles::*,
};
use calc_value::{CellKey, SheetId};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileApply {
    Staged,
    Applied(TileBarrier),
    Ignored,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileMirrorError {
    Admission,
    Continuity,
    Fragment,
    Identity,
    Version,
    Limit,
    Barrier,
    Address,
}

#[derive(Clone, Debug, PartialEq)]
struct Staging {
    stamp: TileStamp,
    fragment: u32,
    closed: bool,
    /// A reset replaces the committed root; any other publication is a delta over it, applied
    /// at completion: a cell is its new value, or `None` when the publication removed it.
    reset: bool,
    cells: BTreeMap<CellKey, Option<Cell>>,
    geometry: BTreeMap<SheetId, Geometry>,
    cells_started: bool,
    /// What the root would retain once the delta is applied, kept running (cells and geometry).
    retained: usize,
    /// How many cells the root would hold once the delta is applied.
    cell_count: usize,
    bytes: usize,
    records: usize,
}

/// Only completed publications can be read by a RenderPlan or accessibility projection.
/// A rejected fragment never changes the committed cells. Recovery requires an explicit reset.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewMirror {
    stamp: Option<TileStamp>,
    staging: Option<Staging>,
    cells: BTreeMap<CellKey, Cell>,
    geometry: BTreeMap<SheetId, Geometry>,
    /// What the committed cells and geometry retain, kept running.
    retained: usize,
    failed: bool,
}
impl ViewMirror {
    pub fn stamp(&self) -> Option<TileStamp> {
        self.stamp
    }
    pub fn needs_reset(&self) -> bool {
        self.failed
    }
    pub fn cell(&self, at: CellKey) -> Option<&Cell> {
        self.cells.get(&at)
    }
    pub fn cells(&self) -> impl Iterator<Item = (&CellKey, &Cell)> {
        self.cells.iter()
    }
    pub fn geometry(&self, sheet: SheetId) -> Option<&Geometry> {
        self.geometry.get(&sheet)
    }
    pub fn invalidate(&mut self) {
        self.failed = true;
        self.staging = None;
    }

    pub fn admit(&mut self, stamp: TileStamp) -> Result<TileApply, TileMirrorError> {
        // Old controls, including old resets, cannot roll back an applied root.
        if self
            .stamp
            .is_some_and(|s| s.workbook == stamp.workbook && stamp.next <= s.next)
        {
            return Ok(TileApply::Ignored);
        }
        let result = self.admit_inner(stamp);
        if result.is_err() {
            self.invalidate();
        }
        result
    }
    fn admit_inner(&mut self, stamp: TileStamp) -> Result<TileApply, TileMirrorError> {
        if stamp.next == 0 || stamp.base.checked_add(1) != Some(stamp.next) {
            return Err(TileMirrorError::Continuity);
        }
        if stamp.geometry_version != stamp.transaction
            || stamp.style_version != stamp.transaction
            || stamp.dictionary != stamp.transaction
        {
            return Err(TileMirrorError::Version);
        }
        if let Some(current) = self.stamp {
            if stamp.id != current.id
                || stamp.workbook != current.workbook
                || stamp.transaction <= current.transaction
            {
                return Err(TileMirrorError::Identity);
            }
            if stamp.revision < current.revision {
                return Err(TileMirrorError::Version);
            }
            if !stamp.reset && (self.failed || stamp.base != current.next) {
                return Err(TileMirrorError::Continuity);
            }
        } else if !stamp.reset {
            return Err(TileMirrorError::Continuity);
        }
        if let Some(pending) = &self.staging {
            if stamp.id != pending.stamp.id || stamp.workbook != pending.stamp.workbook {
                return Err(TileMirrorError::Identity);
            }
            if pending.stamp == stamp {
                return Ok(TileApply::Ignored);
            }
            // Only a newer explicit reset can retire a broken or abandoned transaction.
            if !stamp.reset || stamp.next <= pending.stamp.next {
                return Err(TileMirrorError::Admission);
            }
        }
        self.staging = Some(Staging {
            stamp,
            fragment: 0,
            closed: false,
            reset: stamp.reset,
            cells: BTreeMap::new(),
            geometry: BTreeMap::new(),
            cells_started: false,
            retained: if stamp.reset { 0 } else { self.retained },
            cell_count: if stamp.reset { 0 } else { self.cells.len() },
            bytes: 0,
            records: 0,
        });
        Ok(TileApply::Staged)
    }
    pub fn stage(&mut self, batch: &TileBatch) -> Result<TileApply, TileMirrorError> {
        if self
            .stamp
            .is_some_and(|s| s.workbook == batch.stamp.workbook && batch.stamp.next <= s.next)
        {
            return Ok(TileApply::Ignored);
        }
        let result = self.stage_inner(batch);
        if result.is_err() {
            self.invalidate();
        }
        result
    }
    fn stage_inner(&mut self, batch: &TileBatch) -> Result<TileApply, TileMirrorError> {
        let pending = self.staging.as_mut().ok_or(TileMirrorError::Admission)?;
        if batch.stamp != pending.stamp {
            return Err(TileMirrorError::Identity);
        }
        if pending.closed || batch.fragment != pending.fragment {
            return Err(TileMirrorError::Fragment);
        }
        if batch.retained_bytes() > MAX_TILE_BYTES
            || batch.cells.len() + batch.removed.len() > MAX_TILE_RECORDS
        {
            return Err(TileMirrorError::Limit);
        }
        pending.bytes = pending.bytes.saturating_add(batch.retained_bytes());
        pending.records = pending
            .records
            .saturating_add(batch.cells.len() + batch.removed.len());
        if pending.bytes > MAX_PUBLICATION_BYTES || pending.records > MAX_PUBLICATION_RECORDS {
            return Err(TileMirrorError::Limit);
        }
        if pending.cells_started && !batch.geometry.is_empty() {
            return Err(TileMirrorError::Fragment);
        }
        for (sheet, fragment) in &batch.geometry {
            let sheet = sheet.id();
            match fragment {
                GeometryFragment::Sheet(geometry) => {
                    if pending.geometry.contains_key(&sheet) {
                        return Err(TileMirrorError::Fragment);
                    }
                    let old = if pending.reset { 0 } else { self.geometry.get(&sheet).map_or(0, geometry_bytes) };
                    pending.retained = pending.retained
                        .saturating_sub(old)
                        .saturating_add(geometry_bytes(geometry));
                    pending.geometry.insert(sheet, geometry.clone());
                }
                GeometryFragment::Continued { continuation } => {
                    let geometry = pending.geometry.get_mut(&sheet).ok_or(TileMirrorError::Fragment)?;
                    pending.retained = pending.retained.saturating_add(continuation.retained_bytes());
                    continuation.extend(geometry);
                }
            }
        }
        pending.cells_started |= !batch.cells.is_empty() || !batch.removed.is_empty();
        // The cell now in the root at `at`: the staged value, else the committed one.
        let held =
            |pending: &Staging, committed: &BTreeMap<CellKey, Cell>, at: &CellKey| match pending
                .cells
                .get(at)
            {
                Some(staged) => staged.as_ref().map(Cell::retained_bytes),
                None if pending.reset => None,
                None => committed.get(at).map(Cell::retained_bytes),
            };
        for at in &batch.removed {
            let at = at.cell().ok_or(TileMirrorError::Address)?;
            if let Some(old) = held(pending, &self.cells, &at) {
                pending.retained = pending.retained.saturating_sub(old);
                pending.cell_count -= 1;
            }
            if pending.reset {
                pending.cells.remove(&at);
            } else {
                pending.cells.insert(at, None);
            }
        }
        for cell in &batch.cells {
            let at = cell.at.cell().ok_or(TileMirrorError::Address)?;
            let known = pending.geometry.contains_key(&at.sheet())
                || (!pending.reset && self.geometry.contains_key(&at.sheet()));
            if !known {
                return Err(TileMirrorError::Version);
            }
            match held(pending, &self.cells, &at) {
                Some(old) => pending.retained = pending.retained.saturating_sub(old),
                None => pending.cell_count += 1,
            }
            pending.retained = pending.retained.saturating_add(cell.retained_bytes());
            pending.cells.insert(at, Some(cell.clone()));
        }
        if pending.retained > MAX_PUBLICATION_BYTES {
            return Err(TileMirrorError::Limit);
        }
        if pending.cell_count > MAX_TILE_CELLS {
            return Err(TileMirrorError::Limit);
        }
        pending.fragment = pending
            .fragment
            .checked_add(1)
            .ok_or(TileMirrorError::Limit)?;
        pending.closed = batch.final_fragment;
        Ok(TileApply::Staged)
    }
    pub fn complete(&mut self, barrier: TileBarrier) -> Result<TileApply, TileMirrorError> {
        if self.stamp.is_some_and(|s| {
            s.id == barrier.id && s.workbook == barrier.workbook && barrier.through <= s.next
        }) {
            return Ok(TileApply::Ignored);
        }
        if !self
            .staging
            .as_ref()
            .is_some_and(|s| s.closed && s.stamp.barrier() == barrier)
        {
            self.invalidate();
            return Err(TileMirrorError::Barrier);
        }
        let staged = self.staging.take().expect("checked above");
        if staged.reset {
            self.cells.clear();
            self.geometry.clear();
        }
        for (at, cell) in staged.cells {
            match cell {
                Some(cell) => {
                    self.cells.insert(at, cell);
                }
                None => {
                    self.cells.remove(&at);
                }
            }
        }
        self.geometry.extend(staged.geometry);
        self.retained = staged.retained;
        self.stamp = Some(staged.stamp);
        self.failed = false;
        Ok(TileApply::Applied(barrier))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::{FormatShown, Key, Provenance, Sheet};
    fn cell(row: u32, text: &str) -> Cell {
        Cell {
            at: Key(0, 0, row, 1),
            text: text.into(),
            kind: "number".into(),
            provenance: Provenance::Calculated,
            formula: row == 1,
            format: FormatShown::General,
            style: Default::default(),
            color: None,
            conditional: None,
            input: if row == 1 {
                "=SEQUENCE(2)".into()
            } else {
                String::new()
            },
            why: "calculated".into(),
            owner: None,
            error_meaning: None,
            spill: None,
            exact: None,
            number_as_text: false,
        }
    }
    fn batch(next: u64, reset: bool, cells: Vec<Cell>, removed: Vec<Key>) -> TileBatch {
        TileBatch {
            stamp: TileStamp {
                calculation_through: None,
                id: 1,
                workbook: 7,
                transaction: next,
                base: next - 1,
                next,
                revision: next,
                geometry_version: next,
                style_version: next,
                dictionary: next,
                reset,
            },
            fragment: 0,
            final_fragment: true,
            cells,
            removed,
            geometry: vec![(Sheet(0, 0), GeometryFragment::Sheet(Geometry::default()))],
        }
    }
    fn apply(mirror: &mut ViewMirror, batch: &TileBatch) {
        mirror.admit(batch.stamp).unwrap();
        mirror.stage(batch).unwrap();
        assert_eq!(
            mirror.complete(batch.stamp.barrier()),
            Ok(TileApply::Applied(batch.stamp.barrier()))
        );
    }
    fn texts(m: &ViewMirror) -> Vec<&str> {
        m.cells().map(|(_, c)| c.text.as_str()).collect()
    }

    /// dc-1nbp.20 (17.a, P3): staging a one-cell delta holds the delta, not a copy of the root,
    /// and the running retained count agrees with a recount of the committed root.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_one_cell_delta_does_not_copy_the_root_and_the_retained_count_stays_exact() {
        let recount = |m: &ViewMirror| {
            m.cells().fold(0usize, |n, (_, c)| n + c.retained_bytes())
                + m.geometry.values().map(geometry_bytes).sum::<usize>()
        };
        let mut mirror = ViewMirror::default();
        let rows: Vec<Cell> = (1..=200).map(|row| cell(row, "1")).collect();
        apply(&mut mirror, &batch(1, true, rows, vec![]));
        assert_eq!(mirror.retained, recount(&mirror));
        let delta = batch(
            2,
            false,
            vec![cell(5, "a longer text")],
            vec![Key(0, 0, 6, 1)],
        );
        mirror.admit(delta.stamp).unwrap();
        assert_eq!(mirror.staging.as_ref().unwrap().cells.len(), 0);
        mirror.stage(&delta).unwrap();
        assert_eq!(mirror.staging.as_ref().unwrap().cells.len(), 2);
        assert_eq!(
            mirror.cells().count(),
            200,
            "nothing is observable before completion"
        );
        mirror.complete(delta.stamp.barrier()).unwrap();
        assert_eq!(mirror.cells().count(), 199);
        assert_eq!(
            mirror
                .cell(CellKey::new(Sheet(0, 0).id(), 5, 1).unwrap())
                .unwrap()
                .text,
            "a longer text"
        );
        assert_eq!(mirror.retained, recount(&mirror));
        let reinsert = batch(3, false, vec![cell(6, "back")], vec![]);
        apply(&mut mirror, &reinsert);
        assert_eq!(mirror.cells().count(), 200);
        assert_eq!(mirror.retained, recount(&mirror));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn spill_growth_shrink_and_geometry_commit_only_after_the_completion_barrier() {
        let mut mirror = ViewMirror::default();
        apply(
            &mut mirror,
            &batch(1, true, vec![cell(1, "1"), cell(2, "2")], vec![]),
        );
        let mut first = batch(2, false, vec![cell(1, "10")], vec![Key(0, 0, 2, 1)]);
        first.final_fragment = false;
        let expected_geometry = Geometry {
            default_row_height: Some(30.),
            merges: vec![crate::projection::Area(Key(0, 0, 1, 1), Key(0, 0, 2, 2))],
            edit_refusal: Some("published preflight refusal".into()),
            ..Default::default()
        };
        first.geometry[0].1 = GeometryFragment::Sheet(expected_geometry.clone());
        mirror.admit(first.stamp).unwrap();
        mirror.stage(&first).unwrap();
        assert_eq!(texts(&mirror), ["1", "2"]);
        assert!(mirror.geometry(Sheet(0, 0).id()).unwrap().merges.is_empty());
        assert!(
            mirror
                .geometry(Sheet(0, 0).id())
                .unwrap()
                .edit_refusal
                .is_none()
        );
        assert_eq!(
            mirror
                .geometry(Sheet(0, 0).id())
                .unwrap()
                .default_row_height,
            None
        );
        let mut last = first.clone();
        last.fragment = 1;
        last.final_fragment = true;
        last.geometry.clear();
        last.removed.clear();
        last.cells = vec![cell(3, "30")];
        mirror.stage(&last).unwrap();
        assert_eq!(texts(&mirror), ["1", "2"]); // even final_fragment alone is not completion
        mirror.complete(last.stamp.barrier()).unwrap();
        assert_eq!(texts(&mirror), ["10", "30"]);
        assert_eq!(
            mirror
                .geometry(Sheet(0, 0).id())
                .unwrap()
                .default_row_height,
            Some(30.)
        );
        assert_eq!(mirror.stamp(), Some(last.stamp));
        assert_eq!(
            mirror.geometry(Sheet(0, 0).id()).unwrap().merges,
            expected_geometry.merges
        );
        assert_eq!(
            mirror.geometry(Sheet(0, 0).id()).unwrap().edit_refusal,
            expected_geometry.edit_refusal
        );
        let sheet = Sheet(0, 0).id();
        let shown: Vec<_> = mirror.cells().filter_map(|(_, c)| c.shown()).collect();
        let mut plan = crate::render_plan::build_render_plan_with(
            &shown,
            &crate::geometry::GridMetrics::default(),
            &crate::geometry::Viewport {
                width: 400.,
                height: 200.,
                ..Default::default()
            },
            100,
            20,
            &crate::render_plan::PlanOptions {
                geometry: mirror.geometry(sheet),
                ..Default::default()
            },
        );
        plan.attach_semantics(
            &mirror,
            sheet,
            &[calc_value::GridArea::cell(
                calc_value::CellKey::new(sheet, 2, 2).unwrap(),
            )],
            (2, 2),
        );
        let semantic: Vec<_> = plan.semantic_rows.iter().flat_map(|r| &r.cells).collect();
        let active: Vec<_> = semantic.iter().filter(|c| c.active).collect();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].address, "A1");
        assert_eq!(active[0].formula.as_deref(), Some("=SEQUENCE(2)"));
        assert!(
            plan.announcement
                .contains("10, calculated, formula =SEQUENCE(2)")
        );
        assert_eq!(plan.selection_announcement, "Selection B2");
        assert_eq!((active[0].row_span, active[0].col_span), (2, 2));
        assert!(
            active[0].selected && active[0].editability.checked && !active[0].editability.can_begin
        );
        assert!(
            !semantic
                .iter()
                .any(|c| matches!(c.address.as_str(), "B1" | "A2" | "B2"))
        );
        assert_eq!(plan.publication, mirror.stamp());
        let mut uncommitted = batch(3, false, vec![cell(1, "999")], vec![]);
        uncommitted.final_fragment = false;
        mirror.admit(uncommitted.stamp).unwrap();
        mirror.stage(&uncommitted).unwrap();
        plan.attach_semantics(&mirror, sheet, &[], (1, 1));
        assert!(plan.announcement.contains("10, calculated"));
        assert!(!plan.announcement.contains("999"));
        mirror.invalidate();
        plan.attach_semantics(&mirror, sheet, &[], (1, 1));
        assert!(plan.announcement.contains("interrupted"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn missing_or_reordered_fragments_keep_the_committed_root_and_need_an_explicit_reset() {
        let mut m = ViewMirror::default();
        apply(&mut m, &batch(1, true, vec![cell(1, "old")], vec![]));
        let mut broken = batch(2, false, vec![cell(1, "partial")], vec![]);
        m.admit(broken.stamp).unwrap();
        broken.fragment = 1;
        assert_eq!(m.stage(&broken), Err(TileMirrorError::Fragment));
        assert_eq!(texts(&m), ["old"]);
        assert!(m.needs_reset());
        assert_eq!(
            m.admit(batch(3, false, vec![], vec![]).stamp),
            Err(TileMirrorError::Continuity)
        );
        apply(&mut m, &batch(4, true, vec![cell(1, "latest")], vec![]));
        assert_eq!(texts(&m), ["latest"]);
        assert!(!m.needs_reset());
        let old = batch(1, true, vec![cell(1, "old")], vec![]);
        assert_eq!(m.admit(old.stamp), Ok(TileApply::Ignored));
        assert_eq!(m.stage(&old), Ok(TileApply::Ignored));
        assert_eq!(m.complete(old.stamp.barrier()), Ok(TileApply::Ignored));
        assert_eq!(texts(&m), ["latest"]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn admission_identity_versions_and_closure_are_required_even_for_equal_values() {
        let original = batch(1, true, vec![cell(1, "1")], vec![]);
        let mut m = ViewMirror::default();
        assert_eq!(m.stage(&original), Err(TileMirrorError::Admission));
        apply(&mut m, &original);
        let mut next = batch(2, false, vec![cell(1, "1")], vec![]);
        next.stamp.geometry_version = 1;
        assert_eq!(m.admit(next.stamp), Err(TileMirrorError::Version));
        next = batch(3, true, vec![cell(1, "1")], vec![]);
        next.stamp.workbook = 8;
        assert_eq!(m.admit(next.stamp), Err(TileMirrorError::Identity));
        let mut next = batch(4, true, vec![cell(1, "1")], vec![]);
        next.final_fragment = false;
        m.admit(next.stamp).unwrap();
        m.stage(&next).unwrap();
        assert_eq!(
            m.complete(next.stamp.barrier()),
            Err(TileMirrorError::Barrier)
        );
        assert_eq!(m.stamp(), Some(original.stamp));
        assert_eq!(texts(&m), ["1"]);
        let next = batch(5, true, vec![cell(1, "1")], vec![]);
        apply(&mut m, &next);
        assert_eq!(texts(&m), ["1"]);
        assert_eq!(m.stamp().unwrap().revision, 5);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn malformed_addresses_missing_geometry_and_excess_records_never_install() {
        let mut address = batch(1, true, vec![cell(1, "x")], vec![]);
        address.cells[0].at.2 = 0;
        let records = batch(1, true, vec![cell(1, "x"); MAX_TILE_RECORDS + 1], vec![]);
        let mut bytes = batch(1, true, vec![cell(1, "x")], vec![]);
        bytes.cells[0].text = "x".repeat(MAX_TILE_BYTES);
        for (b, error) in [
            (address, TileMirrorError::Address),
            (records, TileMirrorError::Limit),
            (bytes, TileMirrorError::Limit),
        ] {
            let mut m = ViewMirror::default();
            m.admit(b.stamp).unwrap();
            assert_eq!(m.stage(&b), Err(error));
            assert!(m.cells().next().is_none());
        }
        let mut b = batch(1, true, vec![cell(1, "x")], vec![]);
        b.geometry.clear();
        let mut m = ViewMirror::default();
        m.admit(b.stamp).unwrap();
        assert_eq!(m.stage(&b), Err(TileMirrorError::Version));
    }
}

//! Same-thread live Range identities and invocation-time reference views. A structural edit
//! updates live handles, never cells individually. Deleted handles never revive on Undo.
use super::StructuralEdit;
use calc_func::value::{CellKey, GridArea, ReferenceLike};
use calc_func::{ReferenceHandleError as Error, ReferenceHandles, StoredReference};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap},
    rc::Rc,
};
#[derive(Debug)]
/// Tracks live retained references within a workbook on the owning thread.
pub struct ReferenceTracker {
    owner: u64,
    next: Cell<u64>,
    epoch: Cell<u64>,
    closed: Cell<bool>,
    table: RefCell<Rc<RefCell<Table>>>,
    leases: RefCell<BTreeMap<u64, usize>>,
    /// The slot of each reference by its areas and whether it is a cell ([`ReferenceLike::is_cell`]), which
    /// equality leaves out: `E2` and the area `E2:E2` are two references to a function that tells them apart.
    index: RefCell<HashMap<(ReferenceLike, bool), u64>>,
}
/// Where the retained references are between two structural edits. An edit starts a new table and leaves the old
/// one to the views pinned before it, so a pin copies nothing. Slots are never used twice.
#[derive(Debug, Default)]
struct Table {
    entries: BTreeMap<u64, ReferenceLike>,
    refused: BTreeSet<u64>,
}
fn key(reference: &ReferenceLike) -> (ReferenceLike, bool) {
    (reference.clone(), reference.is_cell())
}
impl ReferenceTracker {
    /// Creates an empty tracker with a new workbook owner identity.
    pub fn new() -> Rc<Self> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let owner = NEXT
            .fetch_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |n| n.checked_add(1),
            )
            .expect("reference owner identity exhausted");
        Rc::new(Self {
            owner,
            next: Cell::new(1),
            epoch: Cell::new(0),
            closed: Cell::new(false),
            table: RefCell::default(),
            leases: RefCell::default(),
            index: RefCell::default(),
        })
    }
    /// Captures the current retained references for a single invocation.
    pub fn pin(self: &Rc<Self>) -> Rc<ReferenceView> {
        Rc::new(ReferenceView {
            owner: self.clone(),
            epoch: self.epoch.get(),
            table: self.table.borrow().clone(),
        })
    }
    /// Closes the workbook and invalidates every retained handle.
    pub fn close(&self) {
        self.closed.set(true);
        *self.table.borrow().borrow_mut() = Table::default();
        self.leases.borrow_mut().clear();
        self.index.borrow_mut().clear();
    }
    /// Transforms live handles to the locations that survive a structural edit.
    pub fn apply(&self, edit: &StructuralEdit) {
        let mut next = Table::default();
        {
            let pinned = self.table.borrow();
            let pinned = pinned.borrow();
            next.refused.clone_from(&pinned.refused);
            for (slot, reference) in &pinned.entries {
                match transformed(reference, edit) {
                    Ok(Some(moved)) => {
                        next.entries.insert(*slot, moved);
                    }
                    Ok(None) => {}
                    Err(_) => {
                        next.refused.insert(*slot);
                    }
                }
            }
        }
        let mut index = self.index.borrow_mut();
        index.clear();
        index.extend(
            next.entries
                .iter()
                .map(|(slot, reference)| (key(reference), *slot)),
        );
        *self.table.borrow_mut() = Rc::new(RefCell::new(next));
        self.epoch.set(
            self.epoch
                .get()
                .checked_add(1)
                .expect("reference view epoch exhausted"),
        );
    }
    fn retain(&self, reference: &ReferenceLike) -> Result<StoredReference, Error> {
        if self.closed.get() {
            return Err(Error::ClosedWorkbook);
        }
        if let Some(slot) = self.index.borrow().get(&key(reference)).copied() {
            *self.leases.borrow_mut().entry(slot).or_default() += 1;
            return Ok(StoredReference::Tracked {
                owner: self.owner,
                slot,
            });
        }
        let slot = self.next.get();
        self.next.set(
            slot.checked_add(1)
                .expect("range handle identity exhausted"),
        );
        self.table.borrow().borrow_mut().entries.insert(slot, reference.clone());
        self.leases.borrow_mut().insert(slot, 1);
        self.index.borrow_mut().insert(key(reference), slot);
        Ok(StoredReference::Tracked {
            owner: self.owner,
            slot,
        })
    }
}
#[derive(Debug)]
/// Invocation-time view of a workbook’s retained references.
pub struct ReferenceView {
    owner: Rc<ReferenceTracker>,
    epoch: u64,
    table: Rc<RefCell<Table>>,
}
impl ReferenceHandles for ReferenceView {
    fn release(&self, reference: &StoredReference) {
        let StoredReference::Tracked { owner, slot } = reference else {
            return;
        };
        if *owner != self.owner.owner {
            return;
        }
        let mut leases = self.owner.leases.borrow_mut();
        let Some(count) = leases.get_mut(slot) else {
            return;
        };
        *count -= 1;
        if *count != 0 {
            return;
        }
        leases.remove(slot);
        let current = self.owner.table.borrow();
        let removed = current.borrow_mut().entries.remove(slot);
        if let Some(reference) = removed {
            let mut index = self.owner.index.borrow_mut();
            let key = key(&reference);
            if index.get(&key) == Some(slot) {
                index.remove(&key);
            }
        }
        current.borrow_mut().refused.remove(slot);
        self.table.borrow_mut().entries.remove(slot);
    }
    fn retain(&self, reference: &ReferenceLike) -> Result<StoredReference, Error> {
        if self.epoch != self.owner.epoch.get() {
            return Err(Error::ExpiredView);
        }
        self.owner.retain(reference)
    }
    fn resolve(&self, reference: &StoredReference) -> Result<ReferenceLike, Error> {
        if self.owner.closed.get() {
            return Err(Error::ClosedWorkbook);
        }
        match reference {
            StoredReference::Tracked { owner, slot }
                if *owner == self.owner.owner && self.table.borrow().refused.contains(slot) =>
            {
                Err(Error::NotModelledEdit)
            }
            StoredReference::Tracked { owner, slot } if *owner == self.owner.owner => self
                .table
                .borrow()
                .entries
                .get(slot)
                .filter(|_| self.owner.leases.borrow().contains_key(slot))
                .cloned()
                .ok_or(Error::Deleted),
            _ => Err(Error::ForeignWorkbook),
        }
    }
}
/// Where a Range of a program stands after a cut (Excel 16.0.20729): it goes along when the cut takes all of it, but keeps
/// its sheet when that is another one; it is gone when the cells came over all of it; else it stays.
fn after_cut(area: GridArea, from: GridArea, to: CellKey) -> Option<GridArea> {
    if area.intersection(from) == Some(area) {
        let moved = |at: CellKey| {
            CellKey::new(area.sheet(), to.row() + at.row() - from.first().row(), to.column() + at.column() - from.first().column()).ok()
        };
        return GridArea::new(moved(area.first())?, moved(area.last())?).ok();
    }
    let last = CellKey::new(to.sheet(), to.row() + from.row_count() - 1, to.column() + from.column_count() - 1).ok();
    let covered = last.and_then(|last| GridArea::new(to, last).ok());
    (covered.and_then(|covered| area.intersection(covered)) != Some(area)).then_some(area)
}

fn transformed(
    reference: &ReferenceLike,
    edit: &StructuralEdit,
) -> Result<Option<ReferenceLike>, Error> {
    let areas: Vec<GridArea> = reference
        .areas()
        .iter()
        .flat_map(|area| match edit {
            StructuralEdit::MoveCells { area: from, to, .. } => after_cut(*area, *from, *to).into_iter().collect(),
            _ => edit.tracked_areas(*area),
        })
        .collect();
    // A Range cannot span sheets. Refuse that partial-cross-sheet shape rather than widen it.
    if areas.is_empty() {
        Ok(None)
    } else if let ([area], true) = (areas.as_slice(), reference.is_cell())
        && area.cell_count() == 1
    {
        Ok(Some(ReferenceLike::cell(area.first())))
    } else {
        ReferenceLike::from_areas(areas)
            .map(Some)
            .map_err(|_| Error::NotModelledEdit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_func::value::{CellKey, IdAllocator, SheetId};
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn release_preserves_other_holders_and_removes_the_last_live_tracker_slot() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let range = ReferenceLike::cell(CellKey::new(sheet, 2, 1).unwrap());
        let tracker = ReferenceTracker::new();
        let first = tracker.pin();
        let handle = first.retain(&range).unwrap();
        let second = tracker.pin();
        assert_eq!(second.retain(&range).unwrap(), handle);
        first.release(&handle);
        assert_eq!(second.resolve(&handle).unwrap(), range);
        tracker.apply(&StructuralEdit::Insert {
            sheet,
            axis: super::super::EditAxis::Rows,
            first: 1,
            count: 1,
        });
        // Releasing through the admitted old view also removes the transformed entry/index.
        second.release(&handle);
        assert!(tracker.table.borrow().borrow().entries.is_empty());
        assert!(tracker.index.borrow().is_empty());
        assert!(tracker.leases.borrow().is_empty());
        assert_eq!(first.resolve(&handle), Err(Error::Deleted));
        let next = tracker.pin().retain(&range).unwrap();
        assert_ne!(next, handle, "released identities never revive");
    }
    /// Every call of a macro's function pins the references, so a pin costs nothing however many there are.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_pin_shares_the_references_until_an_edit() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let range = ReferenceLike::cell(CellKey::new(sheet, 2, 1).unwrap());
        let tracker = ReferenceTracker::new();
        let first = tracker.pin();
        let handle = first.retain(&range).unwrap();
        let second = tracker.pin();
        assert!(Rc::ptr_eq(&first.table, &second.table));
        tracker.apply(&StructuralEdit::Insert { sheet, axis: super::super::EditAxis::Rows, first: 1, count: 1 });
        let third = tracker.pin();
        assert!(!Rc::ptr_eq(&second.table, &third.table));
        assert_eq!(second.resolve(&handle).unwrap(), range);
        assert_eq!(third.resolve(&handle).unwrap(), ReferenceLike::cell(CellKey::new(sheet, 3, 1).unwrap()));
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn partial_cell_shift_splits_a_live_range_and_keeps_its_admitted_view() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = ids.issue().unwrap();
        let cell = |row, column| CellKey::new(sheet, row, column).unwrap();
        let area = GridArea::new(cell(2, 1), cell(3, 2)).unwrap();
        let tracker = ReferenceTracker::new();
        let admitted = tracker.pin();
        let handle = admitted
            .retain(&ReferenceLike::from_areas(vec![area]).unwrap())
            .unwrap();
        tracker.apply(&StructuralEdit::ShiftCells {
            area: GridArea::cell(cell(2, 1)),
            down: true,
            insert: true,
        });
        assert_eq!(admitted.resolve(&handle).unwrap().areas(), &[area]);
        let current = tracker.pin().resolve(&handle).unwrap();
        assert_eq!(
            current.areas(),
            &[
                GridArea::new(cell(2, 2), cell(3, 2)).unwrap(),
                GridArea::new(cell(3, 1), cell(4, 1)).unwrap()
            ]
        );
        assert_eq!(
            admitted.retain(&ReferenceLike::from_areas(vec![area]).unwrap()),
            Err(Error::ExpiredView)
        );
        tracker.close();
        assert_eq!(admitted.resolve(&handle), Err(Error::ClosedWorkbook));
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_cut_takes_whole_ranges_along_on_their_sheet_and_ends_those_it_covers() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let (source, target) = (ids.issue().unwrap(), ids.issue().unwrap());
        let cell = |sheet, row, column| CellKey::new(sheet, row, column).unwrap();
        let area = |sheet, rows: (u32, u32)| {
            ReferenceLike::from_areas(vec![GridArea::new(cell(sheet, rows.0, 1), cell(sheet, rows.1, 1)).unwrap()]).unwrap()
        };
        let cut = |to: CellKey| StructuralEdit::MoveCells {
            area: GridArea::cell(cell(source, 1, 1)),
            to,
            source_name: "Source".into(),
            target_name: "Target".into(),
        };
        let tracker = ReferenceTracker::new();
        let view = tracker.pin();
        let [whole, part, covered] = [area(source, (1, 1)), area(source, (1, 2)), area(source, (9, 9))].map(|range| view.retain(&range).unwrap());
        tracker.apply(&cut(cell(target, 5, 1)));
        assert_eq!(tracker.pin().resolve(&whole).unwrap().areas(), area(source, (5, 5)).areas());
        assert_eq!(tracker.pin().resolve(&part), Ok(area(source, (1, 2))));
        tracker.apply(&cut(cell(source, 9, 1)));
        assert_eq!(tracker.pin().resolve(&part), Ok(area(source, (1, 2))));
        assert_eq!(tracker.pin().resolve(&covered), Err(Error::Deleted));
    }
}

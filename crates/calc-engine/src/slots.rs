//! Slot storage for calculation scratch and immutable requirement cuts.
use std::collections::BTreeMap;
use calc_value::NodeId;
use std::sync::Arc;

/// Small closures allocate only their members, including members near the end of a large
/// workbook. Large closures switch to direct indexing; iteration always follows slot order.
#[derive(Debug)]
pub(crate) enum Slots<T> {
    Sparse {
        entries: BTreeMap<u32, T>,
        slots: usize,
    },
    Dense(Vec<Option<T>>),
}
impl<T> Default for Slots<T> {
    fn default() -> Self {
        Self::new(usize::MAX, 0)
    }
}
impl<T> Slots<T> {
    pub fn new(slots: usize, expected: usize) -> Self {
        if expected > 0 && expected >= slots.div_ceil(4) {
            Self::Dense(std::iter::repeat_with(|| None).take(slots).collect())
        } else {
            Self::Sparse {
                entries: BTreeMap::new(),
                slots,
            }
        }
    }
    pub fn get(&self, slot: u32) -> Option<&T> {
        match self {
            Self::Sparse { entries, .. } => entries.get(&slot),
            Self::Dense(entries) => entries.get(slot as usize)?.as_ref(),
        }
    }
    pub fn get_mut(&mut self, slot: u32) -> Option<&mut T> {
        match self {
            Self::Sparse { entries, .. } => entries.get_mut(&slot),
            Self::Dense(entries) => entries.get_mut(slot as usize)?.as_mut(),
        }
    }
    pub fn remove(&mut self, slot: u32) -> Option<T> {
        match self {
            Self::Sparse { entries, .. } => entries.remove(&slot),
            Self::Dense(entries) => entries.get_mut(slot as usize)?.take(),
        }
    }
    pub fn insert(&mut self, slot: u32, value: T) {
        match self {
            Self::Sparse { entries, slots } => {
                entries.insert(slot, value);
                if entries.len() >= slots.div_ceil(4) {
                    let slots = *slots;
                    self.reserve_dense(slots);
                }
            }
            Self::Dense(entries) => {
                if entries.len() <= slot as usize {
                    entries.resize_with(slot as usize + 1, || None);
                }
                entries[slot as usize] = Some(value);
            }
        }
    }
    pub fn reserve_dense(&mut self, slots: usize) {
        let Self::Sparse { entries, .. } = self else {
            return;
        };
        let size = entries
            .last_key_value()
            .map_or(slots, |(slot, _)| slots.max(*slot as usize + 1));
        let mut dense: Vec<_> = std::iter::repeat_with(|| None).take(size).collect();
        for (slot, value) in std::mem::take(entries) {
            dense[slot as usize] = Some(value);
        }
        *self = Self::Dense(dense);
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        let (sparse, dense) = match self {
            Self::Sparse { entries, .. } => (Some(entries.values()), None),
            Self::Dense(entries) => (None, Some(entries.iter().flatten())),
        };
        sparse
            .into_iter()
            .flatten()
            .chain(dense.into_iter().flatten())
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        let (sparse, dense) = match self {
            Self::Sparse { entries, .. } => (Some(entries.values_mut()), None),
            Self::Dense(entries) => (None, Some(entries.iter_mut().flatten())),
        };
        sparse
            .into_iter()
            .flatten()
            .chain(dense.into_iter().flatten())
    }
    pub fn into_values(self) -> impl Iterator<Item = T> {
        let (sparse, dense) = match self {
            Self::Sparse { entries, .. } => (Some(entries.into_values()), None),
            Self::Dense(entries) => (None, Some(entries.into_iter().flatten())),
        };
        sparse
            .into_iter()
            .flatten()
            .chain(dense.into_iter().flatten())
    }
}

/// Formulas in the order they were put in: put in, taken out and looked for in the same time however many there are.
#[derive(Clone, Debug, Default)]
pub(crate) struct NodeSet {
    /// One more than the place in `nodes`, by slot, in pages of 1024.
    places: Vec<Option<Box<[u32; 1024]>>>,
    nodes: Vec<NodeId>,
}
impl NodeSet {
    pub fn contains(&self, node: NodeId) -> bool {
        self.place(node).is_some()
    }
    fn place(&self, node: NodeId) -> Option<usize> {
        let slot = node.slot() as usize;
        let place = self.places.get(slot >> 10)?.as_ref()?[slot & 1023].checked_sub(1)? as usize;
        (self.nodes[place] == node).then_some(place)
    }
    pub fn insert(&mut self, node: NodeId) {
        match *self.place_mut(node) {
            0 => {
                self.nodes.push(node);
                *self.place_mut(node) = self.nodes.len() as u32;
            }
            place => self.nodes[place as usize - 1] = node,
        }
    }
    pub fn remove(&mut self, node: NodeId) {
        let Some(place) = self.place(node) else { return };
        *self.place_mut(node) = 0;
        self.nodes.swap_remove(place);
        if let Some(moved) = self.nodes.get(place).copied() {
            *self.place_mut(moved) = place as u32 + 1;
        }
    }
    fn place_mut(&mut self, node: NodeId) -> &mut u32 {
        let slot = node.slot() as usize;
        if self.places.len() <= slot >> 10 {
            self.places.resize(slot / 1024 + 1, None);
        }
        &mut self.places[slot >> 10].get_or_insert_with(|| Box::new([0; 1024]))[slot & 1023]
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn iter(&self) -> std::slice::Iter<'_, NodeId> {
        self.nodes.iter()
    }
}

// The upper half of a u32 slot selects a page of pages, its last two bytes the value page and the value.
// A cut shares its root in O(1); a write copies at most the three pages on the way.
type Page<T> = Arc<Vec<Option<T>>>;
type Leaf<T> = Arc<[Option<T>; 256]>;
#[derive(Clone, Debug)]
pub(crate) struct SlotCut<T>(Page<Page<Leaf<T>>>);
impl<T> Default for SlotCut<T> {
    fn default() -> Self {
        Self(Arc::new(Vec::new()))
    }
}

fn page_entry<T: Clone>(page: &mut Page<T>, index: usize, create: impl FnOnce() -> T) -> &mut T {
    let page = Arc::make_mut(page);
    if page.len() <= index {
        page.resize_with(index + 1, || None);
    }
    page[index].get_or_insert_with(create)
}

fn trim_page<T>(page: &mut Vec<Option<T>>) {
    while page.last().is_some_and(Option::is_none) {
        page.pop();
    }
}

fn path(slot: u32) -> [usize; 3] {
    [slot >> 16, slot >> 8 & 0xff, slot & 0xff].map(|index| index as usize)
}

impl<T: Clone> SlotCut<T> {
    /// Where the first page lies, which no other cut held at the same time shares unless it holds
    /// the same values.
    pub fn identity(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
    pub fn get(&self, slot: u32) -> Option<&T> {
        let [a, b, c] = path(slot);
        self.0.get(a)?.as_ref()?.get(b)?.as_ref()?[c].as_ref()
    }
    pub fn insert(&mut self, slot: u32, value: T) {
        let [a, b, c] = path(slot);
        let pages = page_entry(&mut self.0, a, || Arc::new(Vec::new()));
        let leaf = page_entry(pages, b, || Arc::new(std::array::from_fn(|_| None)));
        Arc::make_mut(leaf)[c] = Some(value);
    }
    pub fn remove(&mut self, slot: u32) {
        if self.get(slot).is_none() {
            return;
        }
        let [a, b, c] = path(slot);
        let root = Arc::make_mut(&mut self.0);
        let pages = Arc::make_mut(root[a].as_mut().unwrap());
        let leaf = Arc::make_mut(pages[b].as_mut().unwrap());
        leaf[c] = None;
        if leaf.iter().all(Option::is_none) {
            pages[b] = None;
            trim_page(pages);
        }
        if pages.is_empty() {
            root[a] = None;
            trim_page(root);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn small_work_near_the_last_slot_stays_sparse_and_promotes_without_losing_members() {
        let mut slots = Slots::new(1_000_003, 3);
        for slot in [1_000_002, 1_000_000, 1_000_001] {
            slots.insert(slot, slot);
        }
        assert!(matches!(&slots, Slots::Sparse { entries, .. } if entries.len() == 3));
        assert_eq!(
            slots.iter().copied().collect::<Vec<_>>(),
            vec![1_000_000, 1_000_001, 1_000_002]
        );
        // The dense transition must preserve order and replacements as well as membership.
        slots.reserve_dense(1_000_003);
        slots.insert(1_000_001, 7);
        assert_eq!(
            slots.into_values().collect::<Vec<_>>(),
            vec![1_000_000, 7, 1_000_002]
        );
        let mut growing = Slots::new(16, 1);
        for slot in [15, 8, 9, 10] {
            growing.insert(slot, slot);
        }
        assert!(matches!(&growing, Slots::Dense(_)));
        assert_eq!(
            growing.into_values().collect::<Vec<_>>(),
            vec![8, 9, 10, 15]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn requirement_cuts_keep_old_pages_across_writes_removal_and_directory_boundaries() {
        let keys = [0, 255, 256, 65_535, 65_536, 0x0100_0000, u32::MAX];
        let mut live = SlotCut::default();
        for slot in keys {
            live.insert(slot, slot);
        }
        let admitted = live.clone();
        assert!(Arc::ptr_eq(&live.0, &admitted.0));
        for slot in keys {
            live.insert(slot, 17);
        }
        for slot in keys {
            assert_eq!(admitted.get(slot), Some(&slot));
        }
        let updated = live.clone();
        for slot in keys {
            live.remove(slot);
        }
        assert!(live.0.is_empty());
        for slot in keys {
            assert_eq!(updated.get(slot), Some(&17));
            assert_eq!(admitted.get(slot), Some(&slot));
        }
    }
}

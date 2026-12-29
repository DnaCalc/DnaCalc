//! Spill ranges: the cells an array formula's result fills beside its anchor, owned by the anchor.
//!
//! A dynamic-array formula whose result has more than one value spills it from its anchor over
//! the rectangle of the result's shape, unless a cell of that rectangle other than the anchor
//! holds an input, belongs to another formula's spill or array, or lies past the grid: the anchor
//! then shows `#SPILL!` and fills nothing. A legacy (Ctrl+Shift+Enter) array formula fills the
//! fixed area the file gave it, one element per cell. The rule that a range already filled keeps
//! its cells, so the formula that would cover them shows `#SPILL!`, follows OxCalc
//! `src/oxcalc-core/src/grid/machine/calc_ref_sheet.rs` (`reference_spill_extent_is_blocked`,
//! commit 1bd514ef): an unblocked spill of another anchor blocks, and so does an authored cell.
//! The spill index's blocks follow the reverse index's (`graph.rs`).

use calc_value::{
    ArrayShape, CalcArray, CalcValue, CellKey, GridArea, MAX_COLUMNS, MAX_ROWS, NodeId, SheetId,
    WorksheetErrorCode,
};
use std::collections::{BTreeMap, BTreeSet};

/// A spill in place: the area it fills, its anchor first, and one value per cell of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Spill {
    area: GridArea,
    values: CalcArray,
    fixed: bool,
}

impl Spill {
    /// The cells the spill fills, its anchor the first.
    pub fn area(&self) -> GridArea {
        self.area
    }

    /// The anchor: the cell that holds the formula.
    pub fn anchor(&self) -> CellKey {
        self.area.first()
    }

    /// The same values from the anchor `at`; `None` where they leave the grid.
    pub fn moved_to(&self, at: CellKey) -> Option<Self> {
        let row = at.row() + self.area.row_count() - 1;
        let column = at.column() + self.area.column_count() - 1;
        let area = GridArea::new(at, CellKey::new(at.sheet(), row, column).ok()?).ok()?;
        Some(Self { area, values: self.values.clone(), fixed: self.fixed })
    }

    /// The values of the cells of `part`, which the area holds, from the anchor `at`; `None` where they leave the grid.
    pub fn part_at(&self, part: GridArea, at: CellKey) -> Option<Self> {
        let shape = ArrayShape { rows: part.row_count() as usize, cols: part.column_count() as usize };
        let cell = |row: usize, column: usize| {
            CellKey::new(part.sheet(), part.first().row() + row as u32, part.first().column() + column as u32)
                .expect("a cell of the part")
        };
        let values = (0..shape.rows)
            .flat_map(|row| (0..shape.cols).map(move |column| cell(row, column)))
            .map(|cell| self.value_at(cell).clone())
            .collect();
        let values = CalcArray::new(shape, values)?;
        Self { area: part, values, fixed: self.fixed }.moved_to(at)
    }

    /// The spill with the value `round` gives each of its cells, or the first refusal of it.
    pub(crate) fn rounded<E>(self, round: impl Fn(CellKey, CalcValue) -> Result<CalcValue, E>) -> Result<Self, E> {
        let shape = self.values.shape();
        let first = self.area.first();
        let mut cells = Vec::with_capacity(shape.rows * shape.cols);
        for row in 0..shape.rows {
            for column in 0..shape.cols {
                let at = CellKey::new(first.sheet(), first.row() + row as u32, first.column() + column as u32)
                    .expect("a cell of the spill");
                cells.push(round(at, self.values.get(row, column).expect("one value per cell").clone())?);
            }
        }
        let values = CalcArray::new(shape, cells).expect("one value per cell of the area");
        Ok(Self { values, ..self })
    }

    /// Whether the area is a legacy array formula's, fixed by the file, rather than a dynamic
    /// array's spill.
    pub fn is_fixed(&self) -> bool {
        self.fixed
    }

    /// The values of the area, one per cell.
    pub(crate) fn values(&self) -> &CalcArray {
        &self.values
    }

    /// The value shown at `at`, which must lie in the area.
    pub fn value_at(&self, at: CellKey) -> &CalcValue {
        let row = (at.row() - self.area.first().row()) as usize;
        let column = (at.column() - self.area.first().column()) as usize;
        self.values
            .get(row, column)
            .expect("a spill holds one value per cell of its area")
    }
}

/// What an array result does at its anchor.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SpillOutcome {
    /// The result is one value; nothing spills.
    Scalar(CalcValue),
    /// The result spills over the spill's area.
    Fills(Spill),
    /// The result would cover `extent` (the part of it on the grid), which is blocked: the anchor
    /// shows `#SPILL!`.
    Blocked { extent: GridArea },
}

impl SpillOutcome {
    /// Validate every cell of the installed image, including children. A rejected
    /// child refuses the whole image before any anchor or occupancy is published.
    pub(crate) fn publishable_value(&self) -> Result<CalcValue, crate::NotModeled> {
        if let Self::Fills(spill) = self {
            for value in spill.values.iter_row_major() {
                crate::NotModeled::publishable(value.clone())?;
            }
        }
        crate::NotModeled::publishable(self.anchor_value())
    }

    /// The value the anchor shows.
    pub(crate) fn anchor_value(&self) -> CalcValue {
        match self {
            SpillOutcome::Scalar(value) => value.clone(),
            SpillOutcome::Fills(spill) => spill.value_at(spill.anchor()).clone(),
            SpillOutcome::Blocked { .. } => CalcValue::error(WorksheetErrorCode::Spill),
        }
    }

    /// The cells beside the anchor the formula would cover, whatever blocks them.
    pub(crate) fn extent(&self) -> Option<GridArea> {
        match self {
            SpillOutcome::Scalar(_) => None,
            SpillOutcome::Fills(spill) => Some(spill.area),
            SpillOutcome::Blocked { extent } => Some(*extent),
        }
    }
}

/// A value as a cell of a spill shows it: a blank element as 0, as Excel shows an array element
/// that came from a blank cell; an element that holds an array (a GROUPBY result's, dc-h9u) as
/// #VALUE!, as Excel 16.0.20527 shows it. A callable shows its worksheet core (fn2 q017–020);
/// its identity stays available inside the expression until this publication boundary.
pub(crate) fn shown(value: &CalcValue) -> CalcValue {
    value.shown_as_spill_cell()
}

/// The area a result of `shape` covers from `anchor`, clipped to the grid, and whether it fits.
pub(crate) fn extent_of(anchor: CellKey, shape: ArrayShape) -> (GridArea, bool) {
    let rows = u64::try_from(shape.rows).unwrap_or(u64::MAX);
    let columns = u64::try_from(shape.cols).unwrap_or(u64::MAX);
    let bottom = u64::from(anchor.row()) + rows - 1;
    let right = u64::from(anchor.column()) + columns - 1;
    let fits = bottom <= u64::from(MAX_ROWS) && right <= u64::from(MAX_COLUMNS);
    let last = CellKey::new(
        anchor.sheet(),
        bottom.min(u64::from(MAX_ROWS)) as u32,
        right.min(u64::from(MAX_COLUMNS)) as u32,
    )
    .expect("clipped to the grid");
    (GridArea::new(anchor, last).expect("one sheet"), fits)
}

/// The spill of `array` from `anchor` over `area`, its blank elements shown as 0.
pub(crate) fn spill_of(area: GridArea, array: &CalcArray) -> Spill {
    Spill {
        area,
        values: array.shown_as_spill(),
        fixed: false,
    }
}

/// A complete imported array image, used only by qualified boundary-cache reads.
pub(crate) fn cached_spill(area: GridArea, values: CalcArray, fixed: bool) -> Spill {
    Spill {
        area,
        values,
        fixed,
    }
}

/// The cells of an old array formula over `area`, each with what `value` gives for its place.
pub(crate) fn cells_of(area: GridArea, value: impl Fn(usize) -> CalcValue) -> Spill {
    let shape = ArrayShape { rows: area.row_count() as usize, cols: area.column_count() as usize };
    let values = CalcArray::new(shape, (0..shape.rows * shape.cols).map(value).collect()).expect("a value for each cell");
    Spill { area, values, fixed: true }
}

/// The most cells an array formula fills, as the largest range lifted as an array.
const FILL_LIMIT: u64 = 1 << 24;

/// A legacy array formula's result fitted to its fixed `area`, as Excel fills one: a single value
/// fills every cell, a result of one row is repeated down the rows and one of one column across
/// the columns, and a cell past the result shows #N/A. An area of more than [`FILL_LIMIT`] cells is
/// refused: a file of one tag can declare one over the whole sheet.
pub(crate) fn fill_of(area: GridArea, value: &CalcValue) -> Result<Spill, crate::NotModeled> {
    if area.cell_count() > FILL_LIMIT {
        return Err(crate::NotModeled::Evaluation(calc_fml::EvalFault::NotModelled {
            construct: "an array formula over more than 2^24 cells",
            owner: "dc-b1l",
        }));
    }
    let rows = area.row_count() as usize;
    let columns = area.column_count() as usize;
    let mut cells = Vec::with_capacity(rows * columns);
    for row in 0..rows {
        for column in 0..columns {
            let element = match value.as_array() {
                Some(array) if value.callable_value().is_none() => {
                    let shape = array.shape();
                    let r = if shape.rows == 1 { 0 } else { row };
                    let c = if shape.cols == 1 { 0 } else { column };
                    array.get(r, c).map(shown)
                }
                _ => Some(shown(value)),
            };
            cells.push(element.unwrap_or_else(|| CalcValue::error(WorksheetErrorCode::NA)));
        }
    }
    Ok(Spill {
        area,
        values: CalcArray::new(
            ArrayShape {
                rows,
                cols: columns,
            },
            cells,
        )
        .expect("one value per cell of the area"),
        fixed: true,
    })
}

/// The cells of `extent` other than its first, as at most two rectangles: the rest of the first
/// row, and the rows below it.
pub(crate) fn beside_anchor(extent: GridArea) -> impl Iterator<Item = GridArea> {
    let (first, last) = (extent.first(), extent.last());
    let sheet = first.sheet();
    let cell = |row, column| CellKey::new(sheet, row, column).expect("a cell of the extent");
    let row_rest = (last.column() > first.column()).then(|| {
        GridArea::new(
            cell(first.row(), first.column() + 1),
            cell(first.row(), last.column()),
        )
        .expect("one sheet")
    });
    let below = (last.row() > first.row())
        .then(|| GridArea::new(cell(first.row() + 1, first.column()), last).expect("one sheet"));
    row_rest.into_iter().chain(below)
}

/// Whether the merged area `merge` keeps an array from spilling over `extent`: it covers a cell of it,
/// the anchor too (dc-7f5dt; Excel 16.0.20625: `={1;2;3}` in A1 is #SPILL! when A1:B1 is merged, before
/// or after the entry). An array of one cell spills nowhere: `=SEQUENCE(1)` there stays 1.
pub(crate) fn merge_blocks(extent: GridArea, merge: GridArea) -> bool {
    extent.first() != extent.last() && meets(extent, merge)
}

/// Whether something that is no array stands in `extent`, which the array formula at `anchor` would fill: a cell with
/// an input that is not `cleared`, a merge, a table, a pivot table, or a part of the sheet that is not loaded.
pub(crate) fn stands_in(
    state: &crate::EngineState,
    inputs: &calc_doc_model::ModelRoot,
    anchor: CellKey,
    extent: GridArea,
    cleared: impl Fn(CellKey) -> bool,
) -> bool {
    let definitions = inputs.definitions();
    definitions.pivots().tables().any(|table| table.area.intersection(extent).is_some())
        || inputs.cells(extent).into_iter().flatten().any(|(at, _)| at != anchor && !cleared(at))
        // A formula in a table does not spill (Microsoft's description of #SPILL!, "Table formula"; dc-v3ikr.36), and
        // one outside does not spill into a table, over its blank cells neither (Excel 16.0.20729, engine cases
        // ms-tablespill-*).
        || definitions.tables().iter().any(|table| table.area.intersection(extent).is_some())
        // A merge blocks a spill whether or not its cells hold anything (dc-0hs9q).
        || merged_areas(state, inputs, extent.sheet()).iter().any(|merge| merge_blocks(extent, *merge))
        || definitions.unloaded_in(extent).next().is_some()
}

/// The merged areas of `sheet`: the authored set, or while the sheet keeps its imported ones,
/// what the host's facts say.
pub(crate) fn merged_areas(
    state: &crate::EngineState,
    inputs: &calc_doc_model::ModelRoot,
    sheet: SheetId,
) -> std::sync::Arc<[GridArea]> {
    match (inputs.definitions().merges(sheet), &state.workbook_facts) {
        (Some(authored), _) => authored.into(),
        (None, Some(facts)) => facts.merged_areas(sheet),
        (None, None) => std::sync::Arc::from([]),
    }
}

/// A block's rows and columns: small, so that a range meets few arrays beside it. In workbooks with
/// thousands of one-cell array formulas, larger ones gathered them all (dc-h25d7.6).
const ROW_BLOCK: u32 = 64;
const COLUMN_BLOCK: u32 = 4;
/// An area of more blocks is kept in a list of its sheet's.
const MAX_BLOCKS: u64 = 64;

fn blocks(area: GridArea) -> (std::ops::RangeInclusive<u32>, std::ops::RangeInclusive<u32>) {
    let (first, last) = (area.first(), area.last());
    (
        (first.row() - 1) / ROW_BLOCK..=(last.row() - 1) / ROW_BLOCK,
        (first.column() - 1) / COLUMN_BLOCK..=(last.column() - 1) / COLUMN_BLOCK,
    )
}

fn block_count(area: GridArea) -> u64 {
    let (rows, columns) = blocks(area);
    u64::from(rows.end() - rows.start() + 1) * u64::from(columns.end() - columns.start() + 1)
}

fn meets(one: GridArea, other: GridArea) -> bool {
    let (a, b) = (one.first(), one.last());
    let (c, d) = (other.first(), other.last());
    one.sheet() == other.sheet()
        && a.row() <= d.row()
        && c.row() <= b.row()
        && a.column() <= d.column()
        && c.column() <= b.column()
}

/// Areas by key, with an index that finds those that meet an area or hold a cell without a look at
/// the others.
#[derive(Clone, Debug)]
pub(crate) struct AreaIndex<K> {
    sheets: BTreeMap<SheetId, BTreeMap<K, GridArea>>,
    /// By sheet, column of blocks and row of blocks.
    blocks: BTreeMap<(SheetId, u32, u32), BTreeMap<K, GridArea>>,
    wide: BTreeMap<SheetId, BTreeSet<K>>,
}

impl<K> Default for AreaIndex<K> {
    fn default() -> Self {
        Self { sheets: BTreeMap::new(), blocks: BTreeMap::new(), wide: BTreeMap::new() }
    }
}

impl<K: Copy + Ord> AreaIndex<K> {
    /// Files `area` under `key`, which has none.
    pub(crate) fn insert(&mut self, key: K, area: GridArea) {
        self.sheets.entry(area.sheet()).or_default().insert(key, area);
        if block_count(area) > MAX_BLOCKS {
            self.wide.entry(area.sheet()).or_default().insert(key);
            return;
        }
        let (rows, columns) = blocks(area);
        for row in rows {
            for column in columns.clone() {
                self.blocks.entry((area.sheet(), column, row)).or_default().insert(key, area);
            }
        }
    }

    /// Removes `key`, which was filed with `area`.
    pub(crate) fn remove(&mut self, key: K, area: GridArea) {
        let sheet = area.sheet();
        if let Some(areas) = self.sheets.get_mut(&sheet) {
            areas.remove(&key);
            if areas.is_empty() {
                self.sheets.remove(&sheet);
            }
        }
        if block_count(area) > MAX_BLOCKS {
            if let Some(set) = self.wide.get_mut(&sheet) {
                set.remove(&key);
                if set.is_empty() {
                    self.wide.remove(&sheet);
                }
            }
            return;
        }
        let (rows, columns) = blocks(area);
        for row in rows {
            for column in columns.clone() {
                let block = (sheet, column, row);
                if let Some(held) = self.blocks.get_mut(&block) {
                    held.remove(&key);
                    if held.is_empty() {
                        self.blocks.remove(&block);
                    }
                }
            }
        }
    }

    /// The first key whose area holds `at`.
    pub(crate) fn covering(&self, at: CellKey) -> Option<K> {
        let areas = self.sheets.get(&at.sheet())?;
        let block = (at.sheet(), (at.column() - 1) / COLUMN_BLOCK, (at.row() - 1) / ROW_BLOCK);
        let held = self.blocks.get(&block).into_iter().flatten();
        let wide = self.wide.get(&at.sheet()).into_iter().flatten();
        held.chain(wide.filter_map(|key| areas.get_key_value(key)))
            .find(|(_, area)| area.contains(at))
            .map(|(key, _)| *key)
    }

    /// The keys whose areas meet `area`, each once and in order.
    pub(crate) fn meeting(&self, area: GridArea) -> Vec<K> {
        let Some(areas) = self.sheets.get(&area.sheet()) else {
            return Vec::new();
        };
        let sheet = area.sheet();
        let (rows, columns) = blocks(area);
        // The sheet's areas themselves, when they are fewer than the columns of blocks to look in.
        if u64::from(columns.end() - columns.start() + 1) >= areas.len() as u64 {
            return areas.iter().filter(|(_, held)| meets(**held, area)).map(|(key, _)| *key).collect();
        }
        let mut found = Vec::new();
        for column in columns {
            for (_, held) in self.blocks.range((sheet, column, *rows.start())..=(sheet, column, *rows.end())) {
                found.extend(held.iter().filter(|(_, held)| meets(**held, area)).map(|(key, _)| *key));
            }
        }
        let wide = self.wide.get(&sheet).into_iter().flatten();
        found.extend(wide.filter(|key| areas.get(key).is_some_and(|held| meets(*held, area))));
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// Spills by anchor, with an index that finds the spill covering a cell.
#[derive(Clone, Debug, Default)]
pub(crate) struct SpillIndex {
    by_anchor: BTreeMap<CellKey, Spill>,
    areas: AreaIndex<CellKey>,
}

impl SpillIndex {
    pub(crate) fn is_empty(&self) -> bool {
        self.by_anchor.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.by_anchor.len()
    }

    pub(crate) fn get(&self, anchor: CellKey) -> Option<&Spill> {
        self.by_anchor.get(&anchor)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Spill> {
        self.by_anchor.values()
    }

    pub(crate) fn insert(&mut self, spill: Spill) {
        let anchor = spill.anchor();
        self.remove(anchor);
        self.areas.insert(anchor, spill.area);
        self.by_anchor.insert(anchor, spill);
    }

    pub(crate) fn remove(&mut self, anchor: CellKey) -> Option<Spill> {
        let spill = self.by_anchor.remove(&anchor)?;
        self.areas.remove(anchor, spill.area);
        Some(spill)
    }

    /// Puts in the spills that moved with their cells, each unless it meets another. Deleted rows or columns can
    /// bring a spill onto one above or left of it, or onto an array over fixed cells, which keeps its cells whichever
    /// stands first. Gives those that found no place.
    pub(crate) fn insert_apart(&mut self, mut moved: Vec<Spill>) -> Vec<Spill> {
        moved.sort_by_key(|spill| !spill.is_fixed());
        let mut left = Vec::new();
        for spill in moved {
            if self.meeting(spill.area()).is_empty() {
                self.insert(spill);
            } else {
                left.push(spill);
            }
        }
        left
    }

    /// The spill whose area holds `at`, its anchor included.
    pub(crate) fn covering(&self, at: CellKey) -> Option<&Spill> {
        self.by_anchor.get(&self.areas.covering(at)?)
    }

    /// The spills whose areas meet `area`, each once, in the order of their anchors.
    pub(crate) fn meeting(&self, area: GridArea) -> Vec<&Spill> {
        let anchors = self.areas.meeting(area).into_iter();
        anchors.filter_map(|anchor| self.by_anchor.get(&anchor)).collect()
    }
}

/// The areas a recalculation's array results fill, by the node of the formula.
#[derive(Clone, Debug, Default)]
pub(crate) struct Footprints {
    by_node: BTreeMap<NodeId, GridArea>,
    areas: AreaIndex<NodeId>,
}

impl Footprints {
    pub(crate) fn is_empty(&self) -> bool {
        self.by_node.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.by_node.len()
    }

    pub(crate) fn get(&self, node: NodeId) -> Option<GridArea> {
        self.by_node.get(&node).copied()
    }

    pub(crate) fn insert(&mut self, node: NodeId, area: GridArea) {
        self.remove(node);
        self.areas.insert(node, area);
        self.by_node.insert(node, area);
    }

    pub(crate) fn remove(&mut self, node: NodeId) -> Option<GridArea> {
        let area = self.by_node.remove(&node)?;
        self.areas.remove(node, area);
        Some(area)
    }

    /// The nodes whose areas meet `area`, each once and in order, with their areas.
    pub(crate) fn meeting(&self, area: GridArea) -> impl Iterator<Item = (NodeId, GridArea)> + '_ {
        self.areas.meeting(area).into_iter().filter_map(|node| Some((node, self.get(node)?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_value::IdAllocator;

    fn sheet() -> SheetId {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        sheets.issue().unwrap()
    }

    fn row(values: &[f64]) -> CalcValue {
        CalcValue::array(
            CalcArray::from_rows(vec![values.iter().map(|v| CalcValue::number(*v)).collect()])
                .unwrap(),
        )
    }

    /// A legacy array's fill: a one-row result repeats down the area, and a cell past the
    /// result's columns shows #N/A.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_legacy_fill_repeats_one_row_and_pads_with_na() {
        let s = sheet();
        let area = GridArea::new(
            CellKey::new(s, 1, 1).unwrap(),
            CellKey::new(s, 2, 3).unwrap(),
        )
        .unwrap();
        let fill = fill_of(area, &row(&[1.0, 2.0])).unwrap();
        let at = |r, c| fill.value_at(CellKey::new(s, r, c).unwrap()).clone();
        assert_eq!(at(1, 1), CalcValue::number(1.0));
        assert_eq!(at(2, 2), CalcValue::number(2.0));
        assert_eq!(at(2, 3), CalcValue::error(WorksheetErrorCode::NA));
    }

    /// The index finds the spill covering a cell, and the spills meeting an area, through blocks
    /// and through the wide list.
    /// The areas found by position are those a look at every one finds, as areas come and go.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_areas_found_by_position_are_those_that_meet() {
        let (one, mut state) = (sheet(), 0x9E37_79B9_7F4A_7C15_u64);
        let mut below = |n: u32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 20) % u64::from(n)) as u32
        };
        for size in [3, 40, 400] {
            let mut held: BTreeMap<u32, GridArea> = BTreeMap::new();
            let mut index = AreaIndex::default();
            for round in 0..1_500 {
                let mut area = || {
                    let (row, column) = (1 + below(400), 1 + below(40));
                    let (rows, columns) = match below(6) {
                        0 => (below(20_000), 0),
                        1 => (below(90), below(600)),
                        2 => (MAX_ROWS - row, below(3)),
                        _ => (below(4), below(4)),
                    };
                    let last = CellKey::new(one, row + rows, column + columns).unwrap();
                    GridArea::new(CellKey::new(one, row, column).unwrap(), last).unwrap()
                };
                let (filed, asked) = (area(), area());
                let key = below(size);
                if let Some(old) = held.remove(&key) {
                    index.remove(key, old);
                }
                if round % 3 != 0 {
                    index.insert(key, filed);
                    held.insert(key, filed);
                }
                let all: Vec<u32> = held.iter().filter(|(_, area)| meets(**area, asked)).map(|(key, _)| *key).collect();
                assert_eq!(index.meeting(asked), all);
                let at = asked.first();
                let covering = index.covering(at);
                assert_eq!(covering.is_some(), held.values().any(|area| area.contains(at)));
                assert!(covering.is_none_or(|key| held[&key].contains(at)));
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_index_finds_covering_and_meeting_spills() {
        let s = sheet();
        let key = |r, c| CellKey::new(s, r, c).unwrap();
        let mut index = SpillIndex::default();
        let small = GridArea::new(key(2, 2), key(4, 2)).unwrap();
        let tall = GridArea::new(key(1, 10), key(100_000, 10)).unwrap();
        index.insert(spill_of(
            small,
            &row(&[1.0, 2.0, 3.0])
                .as_array()
                .map(|a| {
                    CalcArray::new(
                        ArrayShape { rows: 3, cols: 1 },
                        a.iter_row_major().cloned().collect(),
                    )
                    .unwrap()
                })
                .unwrap(),
        ));
        let column: Vec<CalcValue> = (0..100_000).map(|i| CalcValue::number(i as f64)).collect();
        index.insert(spill_of(
            tall,
            &CalcArray::new(
                ArrayShape {
                    rows: 100_000,
                    cols: 1,
                },
                column,
            )
            .unwrap(),
        ));
        assert_eq!(
            index.covering(key(3, 2)).map(Spill::anchor),
            Some(key(2, 2))
        );
        assert_eq!(index.covering(key(5, 2)), None);
        assert_eq!(
            index
                .covering(key(99_999, 10))
                .map(|s| s.value_at(key(99_999, 10)).clone()),
            Some(CalcValue::number(99_998.0))
        );
        let whole = GridArea::new(key(1, 1), key(MAX_ROWS, 20)).unwrap();
        assert_eq!(index.meeting(whole).len(), 2);
        index.remove(key(1, 10));
        assert_eq!(index.covering(key(5, 10)), None);
        assert_eq!(index.meeting(whole).len(), 1);
    }
}

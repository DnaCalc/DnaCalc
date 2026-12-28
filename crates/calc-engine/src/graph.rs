//! What a formula node reads, and the reverse indexes that find the nodes reading a changed cell.
//!
//! Every edge belongs to one workbook-wide graph. Cell/area edges name sheets by [`SheetId`];
//! name edges use stable NameId participants from the canonical authored table. Namespace
//! probes, including misses, are binding metadata in this same reverse index.

use calc_doc_model::{Axis, ModelRoot, SheetEntry};
use calc_value::{CellKey, GridArea, GridError, NameId, NameKey, NodeId, SheetId};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Bound;

/// Whole rows or whole columns of one sheet: the positions `first` to `last`, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AxisInterval {
    sheet: SheetId,
    axis: Axis,
    first: u32,
    last: u32,
}

impl AxisInterval {
    /// The positions between `one` and `other` (in either order, both included) on `axis` of
    /// `sheet`; the typed error when either is 0 or past the axis (the row or column checked
    /// first is the smaller).
    pub fn new(sheet: SheetId, axis: Axis, one: u32, other: u32) -> Result<Self, GridError> {
        let (first, last) = (one.min(other), one.max(other));
        let out_of_range = match axis {
            Axis::Rows => GridError::RowOutOfRange,
            Axis::Columns => GridError::ColumnOutOfRange,
        };
        if first == 0 {
            return Err(out_of_range(first));
        }
        if last > axis.size() {
            return Err(out_of_range(last));
        }
        Ok(AxisInterval {
            sheet,
            axis,
            first,
            last,
        })
    }

    /// Return the sheet containing this dependency axis.
    pub const fn sheet(self) -> SheetId {
        self.sheet
    }

    /// Return the address axis within the sheet.
    pub const fn axis(self) -> Axis {
        self.axis
    }

    /// The worksheet rectangle spanning these complete rows or columns.
    pub fn area(self) -> GridArea {
        let full = GridArea::full_sheet(self.sheet);
        let (top, left, bottom, right) = match self.axis {
            Axis::Rows => (self.first, 1, self.last, full.last().column()),
            Axis::Columns => (1, self.first, full.last().row(), self.last),
        };
        let first = CellKey::new(self.sheet, top, left).expect("checked axis interval");
        let last = CellKey::new(self.sheet, bottom, right).expect("checked axis interval");
        GridArea::new(first, last).expect("one worksheet")
    }

    /// The first position, 1-based.
    pub const fn first(self) -> u32 {
        self.first
    }

    /// The last position, 1-based.
    pub const fn last(self) -> u32 {
        self.last
    }
}

/// A three-dimensional reference such as `Jan:Mar!B2:C4`: the same rows and columns on every
/// sheet from one endpoint to the other in the workbook's current sheet order. It is one edge.
/// Which sheets it covers is read from the sheet order of the input snapshot each time it is
/// asked, so moving a sheet in or out of the span needs no change to the edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SheetSpan {
    target: GridArea,
    last: SheetId,
}

impl SheetSpan {
    /// The span of `target`'s rows and columns from `target`'s sheet to `last`.
    pub const fn new(target: GridArea, last: SheetId) -> Self {
        SheetSpan { target, last }
    }

    /// The endpoint the reference names first; `target` lies on it.
    pub const fn first(self) -> SheetId {
        self.target.sheet()
    }

    /// The endpoint the reference names last.
    pub const fn last(self) -> SheetId {
        self.last
    }

    /// The rows and columns, as an area of the first endpoint.
    pub const fn target(self) -> GridArea {
        self.target
    }

    /// The sheets the span covers in the snapshot's current order, from the earlier endpoint to
    /// the later one, both included, borrowed from the snapshot; `None` when the snapshot does
    /// not hold an endpoint.
    pub fn sheets(self, inputs: &ModelRoot) -> Option<&[SheetEntry]> {
        span_members(inputs, self.first(), self.last)
    }
}

/// What a formula node reads, as CalcFml's binding of the node's plan is to state it; the graph
/// keeps each as one edge, never expanded into one edge per cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Prerequisite {
    /// A bound defined-name participant, independent of its caller-relative evaluation.
    Name(NameId),
    /// The value of one cell. Its binding from a direct reference is ceng-m1.2's.
    Cell(CellKey),
    /// The values of every cell of a rectangle. Its binding from a range is ceng-m1.2's.
    Area(GridArea),
    /// The values of every cell of whole rows or whole columns. Its binding from a whole-row or
    /// whole-column reference comes with ceng-m1.2; its other facets are dc-m3u's.
    AxisValue(AxisInterval),
    /// The values of a rectangle on every sheet of a span. Its binding from a 3D reference and
    /// its calculation are dc-m3u's.
    SheetSpan(SheetSpan),
}

impl Prerequisite {
    /// The sheets this prerequisite names: one, or a span's two endpoints.
    /// Whether the cell `at` is one this prerequisite reads (a span's middle sheets aside: a span
    /// covers `at` only on one of its endpoints here).
    pub(crate) fn covers(self, at: CellKey) -> bool {
        match self {
            Prerequisite::Name(_) => false,
            Prerequisite::Cell(cell) => cell == at,
            Prerequisite::Area(area) => area.contains(at),
            Prerequisite::AxisValue(interval) => {
                let position = match interval.axis() {
                    Axis::Rows => at.row(),
                    Axis::Columns => at.column(),
                };
                interval.sheet() == at.sheet()
                    && (interval.first()..=interval.last()).contains(&position)
            }
            Prerequisite::SheetSpan(span) => {
                (span.first() == at.sheet() || span.last() == at.sheet())
                    && Rect::of(span.target()).contains(at.row(), at.column())
            }
        }
    }

    /// Whether some cell of `area` is one this prerequisite reads.
    pub(crate) fn meets_area(self, area: GridArea) -> bool {
        let rect = Rect::of(area);
        match self {
            Prerequisite::Name(_) => false,
            Prerequisite::Cell(cell) => area.contains(cell),
            Prerequisite::Area(own) => {
                own.sheet() == area.sheet() && Rect::of(own).intersects(rect)
            }
            Prerequisite::AxisValue(interval) => {
                let (low, high) = match interval.axis() {
                    Axis::Rows => (rect.top, rect.bottom),
                    Axis::Columns => (rect.left, rect.right),
                };
                interval.sheet() == area.sheet()
                    && low <= interval.last()
                    && interval.first() <= high
            }
            Prerequisite::SheetSpan(span) => {
                (span.first() == area.sheet() || span.last() == area.sheet())
                    && Rect::of(span.target()).intersects(rect)
            }
        }
    }

    /// Whether every cell of `area` is one this prerequisite reads.
    pub(crate) fn contains_area(self, area: GridArea) -> bool {
        match self {
            Prerequisite::Name(_) => false,
            Prerequisite::Cell(cell) => area.cell_count() == 1 && area.first() == cell,
            Prerequisite::Area(own) => own.contains(area.first()) && own.contains(area.last()),
            Prerequisite::AxisValue(_) | Prerequisite::SheetSpan(_) => {
                self.covers(area.first()) && self.covers(area.last())
            }
        }
    }

    /// The shared read the reverse index files this prerequisite as; `None` for a name and for one
    /// cell, whose readers it keeps with the cell.
    pub(crate) fn group(self) -> Option<ReadGroup> {
        match self {
            Prerequisite::Name(_) | Prerequisite::Cell(_) => None,
            Prerequisite::Area(area) => Some(ReadGroup::Rect(area.sheet(), Rect::of(area))),
            Prerequisite::AxisValue(interval) => {
                let (sheet, first, last) = (interval.sheet(), interval.first(), interval.last());
                Some(match interval.axis() {
                    Axis::Rows => ReadGroup::Rows(sheet, first, last),
                    Axis::Columns => ReadGroup::Columns(sheet, first, last),
                })
            }
            Prerequisite::SheetSpan(span) => Some(ReadGroup::Span(
                span.first(),
                span.last(),
                Rect::of(span.target()),
            )),
        }
    }

    pub(crate) fn sheets(self) -> impl Iterator<Item = SheetId> {
        match self {
            Prerequisite::Name(_) => [None, None],
            Prerequisite::Cell(at) => [Some(at.sheet()), None],
            Prerequisite::Area(area) => [Some(area.sheet()), None],
            Prerequisite::AxisValue(interval) => [Some(interval.sheet()), None],
            Prerequisite::SheetSpan(span) => [Some(span.first()), Some(span.last())],
        }
        .into_iter()
        .flatten()
    }
}

/// The sheets from `one` to `other` in `inputs`' order, both included, whichever comes first.
fn span_members(inputs: &ModelRoot, one: SheetId, other: SheetId) -> Option<&[SheetEntry]> {
    let sheets = inputs.sheets();
    let first = sheets.iter().position(|sheet| sheet.id() == one)?;
    let last = sheets.iter().position(|sheet| sheet.id() == other)?;
    Some(&sheets[first.min(last)..=first.max(last)])
}

/// A rectangle's rows and columns without its sheet, ordered so edges can live in sets, and so that
/// the ranges that grow from the same cells, as running totals do, lie together ([`Rect::line`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Rect {
    top: u32,
    left: u32,
    bottom: u32,
    right: u32,
}

impl Ord for Rect {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let key = |rect: &Rect| {
            (
                rect.line(),
                if rect.wide() { rect.right } else { rect.bottom },
            )
        };
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for Rect {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Rect {
    /// Whether it is wider than tall: it then grows to the right, and down otherwise.
    fn wide(self) -> bool {
        self.right - self.left > self.bottom - self.top
    }

    /// What the ranges that grow from the same cells in one direction share: where they begin, the
    /// direction, and the side that stays. In order, each covers the ones before it.
    fn line(self) -> (u32, u32, bool, u32) {
        (
            self.top,
            self.left,
            self.wide(),
            if self.wide() { self.bottom } else { self.right },
        )
    }

    /// The range of its line that grows to `end`, no nearer than its own.
    fn grown_to(self, end: u32) -> Self {
        if self.wide() {
            Rect { right: end, ..self }
        } else {
            Rect {
                bottom: end,
                ..self
            }
        }
    }

    /// This range after half a turn of the sheet, which puts the last row and column first. The ranges
    /// that shrink towards the same cells, as `A1:A$9`, `A2:A$9` do, then grow from them. Turned
    /// again it is itself.
    fn turned(self) -> Self {
        Rect {
            top: !self.bottom,
            left: !self.right,
            bottom: !self.top,
            right: !self.left,
        }
    }

    /// The ranges that end where this one does and begin one row further up or down, or one column if
    /// it is wide, of those with its level and direction.
    fn beside(self) -> impl Iterator<Item = Self> {
        let turned = self.turned();
        let end = if self.wide() {
            turned.right
        } else {
            turned.bottom
        };
        [end.checked_add(1), end.checked_sub(1)]
            .into_iter()
            .flatten()
            .map(move |end| turned.grown_to(end).turned())
            .filter(move |other| {
                (1..=other.bottom).contains(&other.top)
                    && (1..=other.right).contains(&other.left)
                    && other.wide() == self.wide()
                    && level_of(*other) == level_of(self)
            })
    }

    pub(crate) fn of(area: GridArea) -> Self {
        Rect {
            top: area.first().row(),
            left: area.first().column(),
            bottom: area.last().row(),
            right: area.last().column(),
        }
    }

    fn contains(self, row: u32, column: u32) -> bool {
        (self.top..=self.bottom).contains(&row) && (self.left..=self.right).contains(&column)
    }

    fn intersects(self, other: Rect) -> bool {
        self.top <= other.bottom
            && other.top <= self.bottom
            && self.left <= other.right
            && other.left <= self.right
    }
}

/// How many heights and how many widths of block the rectangle index has. A level is one of each,
/// `h * LEVELS + w`, and cuts each sheet into blocks of `16 * 4^h` rows by `4 * 4^w` columns; the
/// largest (262,144 rows, 65,536 columns) is no smaller than a quarter of the grid, so every
/// rectangle fits a level. Height and width are apart so that the ranges of a triangle, a column's
/// cells from the top down or a row's from the left, share blocks only with ranges of their own
/// shape: a cell in blocks as wide as they are tall met thousands that do not hold it (dc-h25d7.6).
const LEVELS: u8 = 8;

/// The rows and columns of a block of `level`.
const fn level_block(level: u8) -> (u32, u32) {
    (
        16 << (2 * (level / LEVELS) as u32),
        4 << (2 * (level % LEVELS) as u32),
    )
}

/// The level a rectangle is filed at: the first whose blocks are at least as tall and as wide as
/// it, so it meets at most two blocks down and two across.
fn level_of(rect: Rect) -> u8 {
    let (rows, columns) = (rect.bottom - rect.top + 1, rect.right - rect.left + 1);
    let height = (0..LEVELS).find(|h| rows <= level_block(h * LEVELS).0);
    let width = (0..LEVELS).find(|w| columns <= level_block(*w).1);
    height.unwrap_or(LEVELS - 1) * LEVELS + width.unwrap_or(LEVELS - 1)
}

/// The levels of a set of them (bit `l` for level `l`), lowest first.
fn levels_in(mut set: u64) -> impl Iterator<Item = u8> {
    std::iter::from_fn(move || {
        let level = (set != 0).then(|| set.trailing_zeros() as u8)?;
        set &= set - 1;
        Some(level)
    })
}

/// The key of the block of `level` that holds the cell at `row` and `column` of `sheet`.
fn block_of(sheet: SheetId, level: u8, row: u32, column: u32) -> BlockKey {
    let (block_rows, block_columns) = level_block(level);
    (
        sheet,
        level,
        (row - 1) / block_rows,
        (column - 1) / block_columns,
    )
}

/// A block of the rectangle index: its sheet, level, block row and block column.
type BlockKey = (SheetId, u8, u32, u32);

/// The hasher of the rectangle index's block keys (dc-10d9): a multiply-rotate hash of the few
/// integers a key holds, in place of the standard library's keyed SipHash, which a lookup of every
/// level for every cell a recalculation orders made a measurable share of ordering. The keys are
/// the engine's own block coordinates, never text a workbook chooses, so a keyed hash buys nothing
/// here.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BlockHasher(u64);

impl BlockHasher {
    const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(Self::SEED);
    }
}

impl Hasher for BlockHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.add(u64::from_le_bytes(word));
        }
    }

    fn write_u8(&mut self, n: u8) {
        self.add(u64::from(n));
    }

    fn write_u32(&mut self, n: u32) {
        self.add(u64::from(n));
    }

    fn write_u64(&mut self, n: u64) {
        self.add(n);
    }

    fn write_usize(&mut self, n: usize) {
        self.add(n as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// The rectangles of a block, each with the nodes that read it. A rectangle lies in one of the two
/// maps, the same one in every block it meets ([`ReverseIndex::place`]).
#[derive(Clone, Debug, Default)]
struct Block {
    /// Those whose line ([`Rect::line`]) is that of the ranges that grow from the same cells.
    growing: BTreeMap<Rect, NodeSet>,
    /// Those that shrink towards the same cells, [`Rect::turned`].
    shrinking: BTreeMap<Rect, NodeSet>,
}

impl Block {
    /// Both maps, each with the cell at `row` and `column` as its rectangles see it, and whether they
    /// are turned.
    fn sides(&self, row: u32, column: u32) -> [(&BTreeMap<Rect, NodeSet>, u32, u32, bool); 2] {
        [
            (&self.growing, row, column, false),
            (&self.shrinking, !row, !column, true),
        ]
    }
}

/// Whether `rects` holds another rectangle of the line of `rect`.
fn has_line(rects: &BTreeMap<Rect, NodeSet>, rect: Rect) -> bool {
    let same =
        |other: Option<(&Rect, &NodeSet)>| other.is_some_and(|(o, _)| o.line() == rect.line());
    same(rects.range(..rect).next_back())
        || same(
            rects
                .range((Bound::Excluded(rect), Bound::Unbounded))
                .next(),
        )
}

/// The blocks a rectangle meets: at most four.
fn blocks_met(sheet: SheetId, rect: Rect) -> impl Iterator<Item = BlockKey> {
    let level = level_of(rect);
    let first = block_of(sheet, level, rect.top, rect.left);
    let last = block_of(sheet, level, rect.bottom, rect.right);
    (first.2..=last.2)
        .flat_map(move |row| (first.3..=last.3).map(move |column| (sheet, level, row, column)))
}

type BlockMap<V> = HashMap<BlockKey, V, BuildHasherDefault<BlockHasher>>;

/// One shared read the reverse index keeps together (dc-1nbp.10): the nodes that read one
/// rectangle of a sheet, one span of whole rows or of whole columns of a sheet, or one rectangle
/// on every sheet of a 3-D span. A recalculation's dependency closure gives each cell such a read
/// covers the group, and the group its readers once, rather than every cell every reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ReadGroup {
    Rect(SheetId, Rect),
    Rows(SheetId, u32, u32),
    Columns(SheetId, u32, u32),
    Span(SheetId, SheetId, Rect),
}

impl ReadGroup {
    /// Whether the prerequisite this group is of [`Prerequisite::covers`] the cell `at`, one of the
    /// cells the group covers: a 3-D span does so on the sheets of its two endpoints only.
    pub(crate) fn placed_covers(self, at: CellKey) -> bool {
        match self {
            ReadGroup::Rect(..) | ReadGroup::Rows(..) | ReadGroup::Columns(..) => true,
            ReadGroup::Span(first, last, _) => first == at.sheet() || last == at.sheet(),
        }
    }

    /// The cells the group's readers read on one sheet: the rectangle, or the whole rows or columns;
    /// `None` for a 3-D span, whose cells lie on several sheets.
    pub(crate) fn subject(self) -> Option<GridArea> {
        let corner = |sheet, row, column| CellKey::new(sheet, row, column).ok();
        match self {
            ReadGroup::Rect(sheet, rect) => GridArea::new(
                corner(sheet, rect.top, rect.left)?,
                corner(sheet, rect.bottom, rect.right)?,
            )
            .ok(),
            ReadGroup::Rows(sheet, first, last) => {
                AxisInterval::new(sheet, Axis::Rows, first, last)
                    .ok()
                    .map(AxisInterval::area)
            }
            ReadGroup::Columns(sheet, first, last) => {
                AxisInterval::new(sheet, Axis::Columns, first, last)
                    .ok()
                    .map(AxisInterval::area)
            }
            ReadGroup::Span(..) => None,
        }
    }
}

/// The first and the last node ID, the bounds of a range over the edges of one span.
const FIRST_NODE: NodeId = NodeId::from_parts(0, 0);
const LAST_NODE: NodeId = NodeId::from_parts(u32::MAX, u32::MAX);

/// One stored rectangle edge: the node that reads it and its rows and columns (the sheet is the
/// key it is filed under).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct RectEdge {
    node: NodeId,
    rect: Rect,
}

/// One stored axis-value edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct AxisEdge {
    first: u32,
    last: u32,
    node: NodeId,
}

/// One stored span edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SpanEdge {
    node: NodeId,
    first: SheetId,
    last: SheetId,
    rect: Rect,
}

/// The reverse indexes of the one graph: from an input to the nodes whose prerequisites read it.
/// Cell edges are keyed by cell; rectangle edges are filed in the blocks they meet at the level of
/// blocks of their own size, with the nodes reading one rectangle kept together, and checked for
/// containment (a cell's query looks in one block per level); axis-value edges are kept per sheet and axis;
/// span edges are kept once each and resolved against the snapshot's sheet order.
#[derive(Clone, Debug, Default)]
pub(crate) struct ReverseIndex {
    cells: BTreeMap<CellKey, NodeSet>,
    names: BTreeMap<NameId, NodeSet>,
    namespace: BTreeMap<NameKey, NodeSet>,
    name_bindings: BTreeMap<NodeId, Vec<calc_fml::reference::NameBindingProof>>,
    name_edges: BTreeMap<(NameId, NameId), NodeSet>,
    /// Each block's rectangles, each with the nodes that read it. A rectangle is filed in every
    /// block of its level it meets (at most four).
    rect_blocks: BlockMap<Block>,
    /// The levels at which a rectangle has been filed (bit `l` for level `l`), so a cell's query
    /// looks only in those; a level whose last rectangle was removed keeps its bit.
    rect_levels: u64,
    /// How many times an edge has been filed or removed: the readers a query found stand while
    /// this is unchanged (dc-10d9, [`crate::recalc::ReadersCache`]).
    epoch: u64,
    rects_by_sheet: BTreeMap<SheetId, BTreeSet<RectEdge>>,
    row_values: BTreeMap<SheetId, BTreeSet<AxisEdge>>,
    column_values: BTreeMap<SheetId, BTreeSet<AxisEdge>>,
    spans: BTreeSet<SpanEdge>,
}

impl ReverseIndex {
    /// Rebuild discards every derived edge. Retire the index in one traversal,
    /// retaining a changed epoch so an existing readers cache cannot match it.
    pub(crate) fn clear(&mut self) {
        let epoch = self.epoch.checked_add(1).expect("graph epoch exhausted");
        *self = Self {
            epoch,
            ..Self::default()
        };
    }

    pub(crate) fn name_bindings(&self, node: NodeId) -> &[calc_fml::reference::NameBindingProof] {
        self.name_bindings.get(&node).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn set_name_bindings(
        &mut self,
        node: NodeId,
        proofs: Vec<calc_fml::reference::NameBindingProof>,
    ) {
        // A name read by many cells (an add-in function's, say) has one long sorted list of them:
        // taking a cell out and putting it back moves the rest of the list twice, at every
        // calculation of every cell.
        if self.name_bindings(node) == proofs {
            return;
        }
        if let Some(old) = self.name_bindings.remove(&node) {
            for proof in old {
                for probe in proof.probes {
                    update(&mut self.namespace, probe.key, node, false);
                }
                if let (Some(parent), Some(child)) = (proof.parent, proof.resolved) {
                    update(&mut self.name_edges, (parent, child.id), node, false);
                }
            }
        }
        for proof in &proofs {
            for probe in &proof.probes {
                update(&mut self.namespace, probe.key.clone(), node, true);
            }
            if let (Some(parent), Some(child)) = (proof.parent, proof.resolved) {
                update(&mut self.name_edges, (parent, child.id), node, true);
            }
        }
        if !proofs.is_empty() {
            self.name_bindings.insert(node, proofs);
        }
    }

    pub(crate) fn name_dependents(&self, id: NameId, out: &mut impl Extend<NodeId>) {
        out.extend(
            self.names
                .get(&id)
                .into_iter()
                .flat_map(|nodes| nodes.iter().copied()),
        );
    }

    pub(crate) fn namespace_dependents(&self, key: &NameKey, out: &mut impl Extend<NodeId>) {
        out.extend(
            self.namespace
                .get(key)
                .into_iter()
                .flat_map(|nodes| nodes.iter().copied()),
        );
    }

    pub(crate) fn name_children(&self, id: NameId) -> Vec<NameId> {
        self.name_edges
            .range((id, NameId::from_parts(0, 0))..)
            .take_while(|((parent, _), _)| *parent == id)
            .map(|((_, child), _)| *child)
            .collect()
    }

    /// Files `node`'s prerequisites.
    pub(crate) fn insert(&mut self, node: NodeId, prerequisites: &[Prerequisite]) {
        for prerequisite in prerequisites {
            self.file(node, *prerequisite, true);
        }
    }

    /// Removes `node`'s prerequisites, which must be the ones filed for it.
    pub(crate) fn remove(&mut self, node: NodeId, prerequisites: &[Prerequisite]) {
        for prerequisite in prerequisites {
            self.file(node, *prerequisite, false);
        }
    }

    /// See [`ReverseIndex::epoch`] (the field).
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Whether `rect` is filed among the rectangles that shrink towards the same cells.
    fn shrinks(&self, sheet: SheetId, rect: Rect) -> bool {
        self.rect_blocks
            .get(&block_of(sheet, level_of(rect), rect.top, rect.left))
            .is_some_and(|block| block.shrinking.contains_key(&rect.turned()))
    }

    /// Where a node that reads `rect` is to be filed: whether among those that shrink towards the same
    /// cells. A new one goes there when it has no line among those that grow, and either one there
    /// or a neighbour that ends where it does and has no line either; such a neighbour then goes
    /// with it. All of a line meet in one block, the one that holds the cells they share.
    fn place(&mut self, sheet: SheetId, rect: Rect) -> bool {
        let level = level_of(rect);
        let alone = |index: &Self, rect: Rect| {
            index
                .rect_blocks
                .get(&block_of(sheet, level, rect.top, rect.left))
                .is_none_or(|block| !has_line(&block.growing, rect))
        };
        if let Some(block) = self
            .rect_blocks
            .get(&block_of(sheet, level, rect.top, rect.left))
        {
            if block.growing.contains_key(&rect) {
                return false;
            }
            if block.shrinking.contains_key(&rect.turned()) {
                return true;
            }
        }
        let Some(end) = self
            .rect_blocks
            .get(&block_of(sheet, level, rect.bottom, rect.right))
        else {
            return false;
        };
        let line = has_line(&end.shrinking, rect.turned());
        let beside: Vec<Rect> = rect
            .beside()
            .filter(|other| end.growing.contains_key(other) && alone(self, *other))
            .collect();
        if !(line || !beside.is_empty()) || !alone(self, rect) {
            return false;
        }
        for other in beside {
            for key in blocks_met(sheet, other) {
                let block = self
                    .rect_blocks
                    .get_mut(&key)
                    .expect("the neighbour is filed");
                let nodes = block
                    .growing
                    .remove(&other)
                    .expect("the neighbour is filed");
                block.shrinking.insert(other.turned(), nodes);
            }
        }
        true
    }

    fn file(&mut self, node: NodeId, prerequisite: Prerequisite, insert: bool) {
        self.epoch += 1;
        match prerequisite {
            Prerequisite::Name(id) => update(&mut self.names, id, node, insert),
            Prerequisite::Cell(at) => update(&mut self.cells, at, node, insert),
            Prerequisite::Area(area) => {
                let edge = RectEdge {
                    node,
                    rect: Rect::of(area),
                };
                let sheet = area.sheet();
                update(&mut self.rects_by_sheet, sheet, edge, insert);
                let rect = edge.rect;
                let level = level_of(rect);
                if insert {
                    self.rect_levels |= 1 << level;
                }
                let shrinks = if insert {
                    self.place(sheet, rect)
                } else {
                    self.shrinks(sheet, rect)
                };
                for key in blocks_met(sheet, rect) {
                    if insert {
                        let block = self.rect_blocks.entry(key).or_default();
                        let (rects, rect) = if shrinks {
                            (&mut block.shrinking, rect.turned())
                        } else {
                            (&mut block.growing, rect)
                        };
                        rects.entry(rect).or_default().insert(node);
                    } else if let Some(block) = self.rect_blocks.get_mut(&key) {
                        if shrinks {
                            update(&mut block.shrinking, rect.turned(), node, false);
                        } else {
                            update(&mut block.growing, rect, node, false);
                        }
                        if block.growing.is_empty() && block.shrinking.is_empty() {
                            self.rect_blocks.remove(&key);
                        }
                    }
                }
            }
            Prerequisite::AxisValue(interval) => {
                let edge = AxisEdge {
                    first: interval.first(),
                    last: interval.last(),
                    node,
                };
                let map = match interval.axis() {
                    Axis::Rows => &mut self.row_values,
                    Axis::Columns => &mut self.column_values,
                };
                update(map, interval.sheet(), edge, insert);
            }
            Prerequisite::SheetSpan(span) => {
                let edge = SpanEdge {
                    node,
                    first: span.first(),
                    last: span.last(),
                    rect: Rect::of(span.target()),
                };
                if insert {
                    self.spans.insert(edge);
                } else {
                    self.spans.remove(&edge);
                }
            }
        }
    }

    /// Adds to `out` every node with a value edge that covers the cell `at`. A node may be added
    /// more than once when more than one of its edges covers the cell.
    pub(crate) fn dependents_of_cell(
        &self,
        inputs: &ModelRoot,
        at: CellKey,
        out: &mut impl Extend<NodeId>,
    ) {
        let (sheet, row, column) = (at.sheet(), at.row(), at.column());
        if let Some(nodes) = self.cells.get(&at) {
            out.extend(nodes.iter().copied());
        }
        if !self.rect_blocks.is_empty() {
            for level in levels_in(self.rect_levels) {
                let Some(block) = self.rect_blocks.get(&block_of(sheet, level, row, column)) else {
                    continue;
                };
                for (rects, row, column, _) in block.sides(row, column) {
                    for (rect, nodes) in rects {
                        if rect.contains(row, column) {
                            out.extend(nodes.iter().copied());
                        }
                    }
                }
            }
        }
        for (map, position) in [(&self.row_values, row), (&self.column_values, column)] {
            let edges = map.get(&sheet).into_iter().flatten();
            out.extend(
                edges
                    .filter(|edge| (edge.first..=edge.last).contains(&position))
                    .map(|edge| edge.node),
            );
        }
        out.extend(
            self.spans
                .iter()
                .filter(|edge| edge.rect.contains(row, column) && covers(inputs, edge, sheet))
                .map(|edge| edge.node),
        );
    }

    /// Adds to `out` the nodes whose cell edges read the cell `at`: with the readers of the groups
    /// [`ReverseIndex::groups_of_cell`] gives, the nodes [`ReverseIndex::dependents_of_cell`]
    /// finds.
    pub(crate) fn cell_dependents(&self, at: CellKey, out: &mut impl Extend<NodeId>) {
        if let Some(nodes) = self.cells.get(&at) {
            out.extend(nodes.iter().copied());
        }
    }

    /// Adds to `out` the shared reads that cover the cell `at` (dc-1nbp.10): each rectangle that
    /// holds it, each span of whole rows or whole columns over its row or column, and each 3-D
    /// span over it. Of the rectangles that grow from the same cells in one direction, or shrink towards
    /// the same cells, as those of a
    /// running total do ([`Rect::line`]), and are filed at one level, only the smallest is given: the
    /// others follow it by [`ReverseIndex::larger_group`], so that a column of n running totals takes
    /// n steps and not n * n / 2 (dc-h25d7.6). Their readers ([`ReverseIndex::group_readers`]) and the cell's own
    /// ([`ReverseIndex::cell_dependents`]) are the nodes [`ReverseIndex::dependents_of_cell`]
    /// finds. A rectangle or an axis span is added once; a 3-D span once for each node that reads
    /// it.
    pub(crate) fn groups_of_cell(&self, inputs: &ModelRoot, at: CellKey, out: &mut Vec<ReadGroup>) {
        let (sheet, row, column) = (at.sheet(), at.row(), at.column());
        if !self.rect_blocks.is_empty() {
            for level in levels_in(self.rect_levels) {
                let Some(block) = self.rect_blocks.get(&block_of(sheet, level, row, column)) else {
                    continue;
                };
                for (rects, row, column, turned) in block.sides(row, column) {
                    let mut from = Bound::Unbounded;
                    while let Some((&rect, _)) = rects.range((from, Bound::Unbounded)).next() {
                        if rect.top > row {
                            break;
                        }
                        let (stays, end, at) = if rect.wide() {
                            (
                                rect.left <= column && rect.bottom >= row,
                                rect.right,
                                column,
                            )
                        } else {
                            ((rect.left..=rect.right).contains(&column), rect.bottom, row)
                        };
                        from = if stays && end < at {
                            Bound::Included(rect.grown_to(at))
                        } else {
                            if stays {
                                let rect = if turned { rect.turned() } else { rect };
                                out.push(ReadGroup::Rect(sheet, rect));
                            }
                            Bound::Excluded(rect.grown_to(u32::MAX))
                        };
                    }
                }
            }
        }
        for (map, position, rows) in [
            (&self.row_values, row, true),
            (&self.column_values, column, false),
        ] {
            let Some(edges) = map.get(&sheet) else {
                continue;
            };
            // One step for each span, not each edge: the edges of one span lie together.
            let mut from = Bound::Unbounded;
            while let Some(edge) = edges.range((from, Bound::Unbounded)).next() {
                if edge.first > position {
                    break;
                }
                if position <= edge.last {
                    out.push(if rows {
                        ReadGroup::Rows(sheet, edge.first, edge.last)
                    } else {
                        ReadGroup::Columns(sheet, edge.first, edge.last)
                    });
                }
                from = Bound::Excluded(AxisEdge {
                    first: edge.first,
                    last: edge.last,
                    node: LAST_NODE,
                });
            }
        }
        out.extend(
            self.spans
                .iter()
                .filter(|edge| edge.rect.contains(row, column) && covers(inputs, edge, sheet))
                .map(|edge| ReadGroup::Span(edge.first, edge.last, edge.rect)),
        );
    }

    /// The next larger rectangle that is read, of those that grow from the same cells as `group` in
    /// its direction ([`Rect::line`]), or shrink towards the same cells if it is filed as one of those
    /// ([`Block`]), and are filed at its level: it covers each cell `group` does.
    pub(crate) fn larger_group(&self, group: ReadGroup) -> Option<ReadGroup> {
        let ReadGroup::Rect(sheet, rect) = group else {
            return None;
        };
        let level = level_of(rect);
        let next = |rects: &BTreeMap<Rect, NodeSet>, rect: Rect| {
            let end = rect.grown_to(u32::MAX);
            let mut after = rects.range((Bound::Excluded(rect), Bound::Included(end)));
            after.next().map(|(next, _)| *next)
        };
        let begin = self
            .rect_blocks
            .get(&block_of(sheet, level, rect.top, rect.left))?;
        let next = if begin.growing.contains_key(&rect) {
            next(&begin.growing, rect)?
        } else {
            let end = self
                .rect_blocks
                .get(&block_of(sheet, level, rect.bottom, rect.right))?;
            next(&end.shrinking, rect.turned())?.turned()
        };
        Some(ReadGroup::Rect(sheet, next))
    }

    /// Adds to `out` the nodes that read `group`: a rectangle's or an axis span's in ID order and
    /// each once, a 3-D span's in ID order.
    pub(crate) fn group_readers(&self, group: ReadGroup, out: &mut impl Extend<NodeId>) {
        match group {
            ReadGroup::Rect(sheet, rect) => {
                let block = block_of(sheet, level_of(rect), rect.top, rect.left);
                if let Some(nodes) = self.rect_blocks.get(&block).and_then(|block| {
                    let growing = block.growing.get(&rect);
                    growing.or_else(|| block.shrinking.get(&rect.turned()))
                }) {
                    out.extend(nodes.iter().copied());
                }
            }
            ReadGroup::Rows(sheet, first, last) | ReadGroup::Columns(sheet, first, last) => {
                let map = if matches!(group, ReadGroup::Rows(..)) {
                    &self.row_values
                } else {
                    &self.column_values
                };
                if let Some(edges) = map.get(&sheet) {
                    let bound = |node| AxisEdge { first, last, node };
                    out.extend(
                        edges
                            .range(bound(FIRST_NODE)..=bound(LAST_NODE))
                            .map(|edge| edge.node),
                    );
                }
            }
            ReadGroup::Span(first, last, rect) => out.extend(
                self.spans
                    .iter()
                    .filter(|edge| edge.first == first && edge.last == last && edge.rect == rect)
                    .map(|edge| edge.node),
            ),
        }
    }

    /// Adds to `out` every node with a value edge that covers at least one cell of `area`, a
    /// node perhaps more than once.
    pub(crate) fn dependents_of_area(
        &self,
        inputs: &ModelRoot,
        area: GridArea,
        out: &mut impl Extend<NodeId>,
    ) {
        // The rectangles of a sheet are looked through one by one for an area, and by block for a cell.
        if area.cell_count() == 1 {
            return self.dependents_of_cell(inputs, area.first(), out);
        }
        out.extend(self.readers_of_area(inputs, area));
    }

    /// Iterates the same reverse-index matches without materializing the whole fan-out.
    pub(crate) fn readers_of_area<'a>(
        &'a self,
        inputs: &'a ModelRoot,
        area: GridArea,
    ) -> impl Iterator<Item = NodeId> + 'a {
        let sheet = area.sheet();
        let rect = Rect::of(area);
        let cells = self
            .cells
            .range(area.first()..=area.last())
            .filter(move |(at, _)| area.contains(**at))
            .flat_map(|(_, nodes)| nodes.iter().copied());
        let rectangles = self
            .rects_by_sheet
            .get(&sheet)
            .into_iter()
            .flatten()
            .filter(move |edge| edge.rect.intersects(rect))
            .map(|edge| edge.node);
        let axes = [
            (&self.row_values, rect.top, rect.bottom),
            (&self.column_values, rect.left, rect.right),
        ]
        .into_iter()
        .flat_map(move |(map, low, high)| {
            map.get(&sheet)
                .into_iter()
                .flatten()
                .filter(move |edge| low <= edge.last && edge.first <= high)
                .map(|edge| edge.node)
        });
        let spans = self
            .spans
            .iter()
            .filter(move |edge| edge.rect.intersects(rect) && covers(inputs, edge, sheet))
            .map(|edge| edge.node);
        cells.chain(rectangles).chain(axes).chain(spans)
    }

    /// Adds to `out` every node with a value edge that covers at least one of `cells`, which all
    /// lie in `area`. The edges that meet `area` are the candidates (a rectangle is read from its
    /// sheet's list of rectangles), and a candidate counts only when one of `cells` lies inside
    /// it: an edge that meets `area` only at other cells adds nothing.
    pub(crate) fn dependents_of_cells_in_area(
        &self,
        inputs: &ModelRoot,
        area: GridArea,
        cells: &[CellKey],
        out: &mut BTreeSet<NodeId>,
    ) {
        debug_assert!(cells.iter().all(|at| area.contains(*at)));
        let sheet = area.sheet();
        let rect = Rect::of(area);
        let covers_one = |edge: Rect| cells.iter().any(|at| edge.contains(at.row(), at.column()));
        out.extend(cells.iter().filter_map(|at| self.cells.get(at)).flatten());
        let edges = self.rects_by_sheet.get(&sheet).into_iter().flatten();
        out.extend(
            edges
                .filter(|edge| edge.rect.intersects(rect) && covers_one(edge.rect))
                .map(|edge| edge.node),
        );
        let row: fn(CellKey) -> u32 = CellKey::row;
        let column: fn(CellKey) -> u32 = CellKey::column;
        for (map, low, high, position) in [
            (&self.row_values, rect.top, rect.bottom, row),
            (&self.column_values, rect.left, rect.right, column),
        ] {
            let edges = map.get(&sheet).into_iter().flatten();
            out.extend(
                edges
                    .filter(|edge| {
                        low <= edge.last
                            && edge.first <= high
                            && cells
                                .iter()
                                .any(|at| (edge.first..=edge.last).contains(&position(*at)))
                    })
                    .map(|edge| edge.node),
            );
        }
        out.extend(
            self.spans
                .iter()
                .filter(|edge| {
                    edge.rect.intersects(rect)
                        && covers_one(edge.rect)
                        && covers(inputs, edge, sheet)
                })
                .map(|edge| edge.node),
        );
    }
}

/// Whether `sheet` lies inside the span in the snapshot's current order. The engine refuses every
/// operation that removes or reorders a sheet, and a snapshot at the state's revision holds every
/// endpoint the state accepted, so an endpoint is never missing here.
fn covers(inputs: &ModelRoot, edge: &SpanEdge, sheet: SheetId) -> bool {
    span_members(inputs, edge.first, edge.last)
        .is_some_and(|members| members.iter().any(|member| member.id() == sheet))
}

fn update<K: Ord, V, S: Members<V>>(map: &mut BTreeMap<K, S>, key: K, value: V, insert: bool) {
    if insert {
        map.entry(key).or_default().add(value);
    } else if let Some(values) = map.get_mut(&key) {
        values.take(&value);
        if values.is_empty() {
            map.remove(&key);
        }
    }
}

/// A set the reverse index keeps its edges in.
trait Members<V>: Default {
    fn add(&mut self, value: V);
    fn take(&mut self, value: &V);
    fn is_empty(&self) -> bool;
}

impl<V: Ord> Members<V> for BTreeSet<V> {
    fn add(&mut self, value: V) {
        self.insert(value);
    }

    fn take(&mut self, value: &V) {
        self.remove(value);
    }

    fn is_empty(&self) -> bool {
        BTreeSet::is_empty(self)
    }
}

/// The nodes reading one cell or one rectangle, in ID order (dc-dxm): most cells are read by one
/// formula or a few, which a BTreeSet holds in a node of eleven slots of its own (about 120 bytes
/// each, for the DTC model's 196,000 cells read). One node is held in place, without an
/// allocation of its own (a workbook's first recalculation files one for most cells it reads);
/// two or more as a sorted Vec.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum NodeSet {
    #[default]
    Empty,
    One(NodeId),
    /// Two nodes or more, sorted.
    Many(Vec<NodeId>),
}

impl NodeSet {
    pub(crate) fn insert(&mut self, node: NodeId) {
        match self {
            NodeSet::Empty => *self = NodeSet::One(node),
            NodeSet::One(held) if *held == node => {}
            NodeSet::One(held) => {
                let held = *held;
                *self = NodeSet::Many(vec![held.min(node), held.max(node)]);
            }
            NodeSet::Many(nodes) => {
                if let Err(at) = nodes.binary_search(&node) {
                    nodes.insert(at, node);
                }
            }
        }
    }

    pub(crate) fn iter(&self) -> std::slice::Iter<'_, NodeId> {
        self.as_slice().iter()
    }

    fn as_slice(&self) -> &[NodeId] {
        match self {
            NodeSet::Empty => &[],
            NodeSet::One(node) => std::slice::from_ref(node),
            NodeSet::Many(nodes) => nodes,
        }
    }
}

impl Members<NodeId> for NodeSet {
    fn add(&mut self, value: NodeId) {
        self.insert(value);
    }

    fn take(&mut self, value: &NodeId) {
        match self {
            NodeSet::One(held) if held == value => *self = NodeSet::Empty,
            NodeSet::Many(nodes) => {
                if let Ok(at) = nodes.binary_search(value) {
                    nodes.remove(at);
                }
                if let [only] = nodes[..] {
                    *self = NodeSet::One(only);
                }
            }
            _ => {}
        }
    }

    fn is_empty(&self) -> bool {
        matches!(self, NodeSet::Empty)
    }
}

impl<'a> IntoIterator for &'a NodeSet {
    type Item = &'a NodeId;
    type IntoIter = std::slice::Iter<'a, NodeId>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_doc_model::{AuthoredRevision, SheetEntry, SheetKey, SheetName, SheetVisibility};
    use calc_value::ExcelText;
    use std::sync::Arc;

    fn test_root(sheet_ids: &[SheetId]) -> Arc<ModelRoot> {
        let entries = sheet_ids
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                let name = SheetName::new(ExcelText::from_interop_assignment(&format!(
                    "Sheet{}",
                    i + 1
                )))
                .unwrap();
                SheetEntry::new(
                    id,
                    SheetKey::new((i + 1) as u32),
                    name,
                    SheetVisibility::Visible,
                )
            })
            .collect();
        ModelRoot::new(AuthoredRevision::new(1), entries).unwrap()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cell_edge_dependents_query_and_removal() {
        let sheet = SheetId::from_parts(1, 1);
        let root = test_root(&[sheet]);
        let cell = CellKey::new(sheet, 2, 3).unwrap();
        let other = CellKey::new(sheet, 2, 4).unwrap();
        let node = NodeId::from_parts(10, 1);

        let mut index = ReverseIndex::default();
        index.insert(node, &[Prerequisite::Cell(cell)]);

        let mut out = Vec::new();
        index.dependents_of_cell(&root, cell, &mut out);
        assert_eq!(out, vec![node]);

        out.clear();
        index.dependents_of_cell(&root, other, &mut out);
        assert!(out.is_empty());

        index.remove(node, &[Prerequisite::Cell(cell)]);
        out.clear();
        index.dependents_of_cell(&root, cell, &mut out);
        assert!(out.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn area_edge_dependents_query_and_containment() {
        let sheet = SheetId::from_parts(1, 1);
        let root = test_root(&[sheet]);
        let area = GridArea::new(
            CellKey::new(sheet, 2, 2).unwrap(),
            CellKey::new(sheet, 4, 4).unwrap(),
        )
        .unwrap();
        let node = NodeId::from_parts(20, 1);

        let mut index = ReverseIndex::default();
        index.insert(node, &[Prerequisite::Area(area)]);

        let mut out = Vec::new();
        index.dependents_of_cell(&root, CellKey::new(sheet, 3, 3).unwrap(), &mut out);
        assert_eq!(out, vec![node]);

        out.clear();
        index.dependents_of_cell(&root, CellKey::new(sheet, 1, 1).unwrap(), &mut out);
        assert!(out.is_empty());

        let overlap = GridArea::new(
            CellKey::new(sheet, 3, 3).unwrap(),
            CellKey::new(sheet, 5, 5).unwrap(),
        )
        .unwrap();
        out.clear();
        index.dependents_of_area(&root, overlap, &mut out);
        assert_eq!(out, vec![node]);
    }

    /// dc-f4ueu.6: whatever ranges are filed and taken away again, in any order, the groups of a cell and
    /// those that follow them are the ranges that hold it, each once; and of ranges that shrink
    /// towards the same cells, or grow from them, a cell's own groups are few.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_groups_of_a_cell_are_the_ranges_that_hold_it() {
        let sheet = SheetId::from_parts(1, 1);
        let root = test_root(&[sheet]);
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        let mut seed = 7u64;
        let mut random = |below: u32| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) as u32) % below
        };
        const SIZE: u32 = 60;
        let (mut together, mut apart) = (0, 0);
        for round in 0..60 {
            // Half the rounds along a row: rows and columns change places.
            let area = |one: (u32, u32), other: (u32, u32)| {
                let cell = |(line, across)| {
                    if round % 2 == 0 {
                        at(line, across)
                    } else {
                        at(across, line)
                    }
                };
                GridArea::new(cell(one), cell(other)).unwrap()
            };
            let mut ranges = Vec::new();
            for each in 0..2 * SIZE {
                let from = each / 2 + 1;
                ranges.push(match round / 2 % 5 {
                    0 => area((from, 1), (SIZE, 1)),
                    1 => area((1, 1), (from, 1)),
                    2 if each % 2 == 0 => area((from, 1), (SIZE, 2)),
                    2 => area((1, 1), (from, 2)),
                    3 => area((from, 1), (from + random(4), 1)),
                    _ => area((1 + random(from), 1), (from, 1 + random(3))),
                });
            }
            for last in (1..ranges.len()).rev() {
                if round % 3 != 0 {
                    ranges.swap(last, random(last as u32 + 1) as usize);
                }
            }
            let mut index = ReverseIndex::default();
            let mut filed: Vec<(NodeId, GridArea)> = Vec::new();
            for (slot, range) in ranges.into_iter().enumerate() {
                let node = NodeId::from_parts(slot as u32, 1);
                index.insert(node, &[Prerequisite::Area(range)]);
                filed.push((node, range));
                if round % 4 == 3 && random(3) == 0 {
                    let (node, range) = filed.swap_remove(random(filed.len() as u32) as usize);
                    index.remove(node, &[Prerequisite::Area(range)]);
                }
            }
            for line in 1..=SIZE {
                let cell = if round % 2 == 0 {
                    at(line, 1)
                } else {
                    at(1, line)
                };
                let mut groups = Vec::new();
                index.groups_of_cell(&root, cell, &mut groups);
                if matches!(round / 2 % 5, 0..=2) && round % 3 == 0 {
                    // One of each height or width of block and each direction.
                    assert!(groups.len() <= 6, "{groups:?}");
                }
                together += groups.len();
                let mut every = BTreeSet::new();
                for group in groups {
                    let mut next = Some(group);
                    while let Some(group) = next {
                        assert!(every.insert(group), "{group:?} twice for {cell:?}");
                        next = index.larger_group(group);
                    }
                }
                let holding: Vec<_> = filed
                    .iter()
                    .filter(|(_, range)| range.contains(cell))
                    .collect();
                let expected: BTreeSet<_> = holding
                    .iter()
                    .map(|(_, range)| ReadGroup::Rect(sheet, Rect::of(*range)))
                    .collect();
                assert_eq!(every, expected);
                apart += every.len();
                let mut readers = Vec::new();
                every
                    .iter()
                    .for_each(|group| index.group_readers(*group, &mut readers));
                readers.sort_unstable();
                let mut nodes: Vec<_> = holding.iter().map(|(node, _)| *node).collect();
                nodes.sort_unstable();
                assert_eq!(readers, nodes);
                let mut direct = Vec::new();
                index.dependents_of_cell(&root, cell, &mut direct);
                direct.sort_unstable();
                assert_eq!(direct, nodes);
            }
            for (node, range) in filed {
                index.remove(node, &[Prerequisite::Area(range)]);
            }
            assert!(index.rect_blocks.is_empty());
        }
        assert!(
            together * 3 < apart,
            "{together} groups of cells for {apart} ranges"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn axis_interval_row_edge_finds_dependents_on_row_hit() {
        let sheet1 = SheetId::from_parts(1, 1);
        let sheet2 = SheetId::from_parts(2, 1);
        let root = test_root(&[sheet1, sheet2]);
        let interval = AxisInterval::new(sheet1, Axis::Rows, 10, 20).unwrap();
        let node = NodeId::from_parts(30, 1);

        let mut index = ReverseIndex::default();
        index.insert(node, &[Prerequisite::AxisValue(interval)]);

        let mut out = Vec::new();
        index.dependents_of_cell(&root, CellKey::new(sheet1, 15, 1).unwrap(), &mut out);
        assert_eq!(out, vec![node]);

        out.clear();
        index.dependents_of_cell(&root, CellKey::new(sheet1, 9, 1).unwrap(), &mut out);
        assert!(out.is_empty());

        out.clear();
        index.dependents_of_cell(&root, CellKey::new(sheet2, 15, 1).unwrap(), &mut out);
        assert!(out.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn axis_interval_column_edge_finds_dependents_on_column_hit() {
        let sheet = SheetId::from_parts(1, 1);
        let root = test_root(&[sheet]);
        let interval = AxisInterval::new(sheet, Axis::Columns, 5, 8).unwrap();
        let node = NodeId::from_parts(40, 1);

        let mut index = ReverseIndex::default();
        index.insert(node, &[Prerequisite::AxisValue(interval)]);

        let mut out = Vec::new();
        index.dependents_of_cell(&root, CellKey::new(sheet, 100, 6).unwrap(), &mut out);
        assert_eq!(out, vec![node]);

        out.clear();
        index.dependents_of_cell(&root, CellKey::new(sheet, 100, 4).unwrap(), &mut out);
        assert!(out.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sheet_span_edge_finds_dependents_on_all_member_sheets() {
        let s1 = SheetId::from_parts(1, 1);
        let s2 = SheetId::from_parts(2, 1);
        let s3 = SheetId::from_parts(3, 1);
        let root = test_root(&[s1, s2, s3]);
        let target = GridArea::new(
            CellKey::new(s1, 2, 2).unwrap(),
            CellKey::new(s1, 3, 3).unwrap(),
        )
        .unwrap();
        let span = SheetSpan::new(target, s3);
        let node = NodeId::from_parts(50, 1);

        let mut index = ReverseIndex::default();
        index.insert(node, &[Prerequisite::SheetSpan(span)]);

        let mut out = Vec::new();
        index.dependents_of_cell(&root, CellKey::new(s1, 2, 2).unwrap(), &mut out);
        assert_eq!(out, vec![node]);

        out.clear();
        index.dependents_of_cell(&root, CellKey::new(s2, 3, 3).unwrap(), &mut out);
        assert_eq!(out, vec![node]);

        out.clear();
        index.dependents_of_cell(&root, CellKey::new(s3, 2, 3).unwrap(), &mut out);
        assert_eq!(out, vec![node]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sheet_span_edge_ignores_sheet_outside_span() {
        let s1 = SheetId::from_parts(1, 1);
        let s2 = SheetId::from_parts(2, 1);
        let s3 = SheetId::from_parts(3, 1);
        let s4 = SheetId::from_parts(4, 1);
        let root = test_root(&[s1, s2, s3, s4]);
        let target = GridArea::new(
            CellKey::new(s1, 2, 2).unwrap(),
            CellKey::new(s1, 3, 3).unwrap(),
        )
        .unwrap();
        let span = SheetSpan::new(target, s3);
        let node = NodeId::from_parts(55, 1);

        let mut index = ReverseIndex::default();
        index.insert(node, &[Prerequisite::SheetSpan(span)]);

        let mut out = Vec::new();
        index.dependents_of_cell(&root, CellKey::new(s4, 2, 2).unwrap(), &mut out);
        assert!(out.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn name_edge_finds_dependents_of_dirtied_name() {
        let name1 = NameId::from_parts(1, 1);
        let name2 = NameId::from_parts(2, 1);
        let node = NodeId::from_parts(60, 1);

        let mut index = ReverseIndex::default();
        index.insert(node, &[Prerequisite::Name(name1)]);

        let mut out = Vec::new();
        index.name_dependents(name1, &mut out);
        assert_eq!(out, vec![node]);

        out.clear();
        index.name_dependents(name2, &mut out);
        assert!(out.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reverse_index_clear_advances_epoch_and_drops_all_indexes() {
        let sheet = SheetId::from_parts(1, 1);
        let root = test_root(&[sheet]);
        let cell = CellKey::new(sheet, 1, 1).unwrap();
        let name = NameId::from_parts(1, 1);
        let node = NodeId::from_parts(70, 1);

        let mut index = ReverseIndex::default();
        index.insert(node, &[Prerequisite::Cell(cell), Prerequisite::Name(name)]);
        let epoch_before = index.epoch();

        index.clear();
        assert!(index.epoch() > epoch_before);

        let mut out = Vec::new();
        index.dependents_of_cell(&root, cell, &mut out);
        assert!(out.is_empty());

        out.clear();
        index.name_dependents(name, &mut out);
        assert!(out.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dependents_of_cells_in_area_filters_candidates_to_touched_cells() {
        let sheet = SheetId::from_parts(1, 1);
        let root = test_root(&[sheet]);
        let area = GridArea::new(
            CellKey::new(sheet, 1, 1).unwrap(),
            CellKey::new(sheet, 2, 2).unwrap(),
        )
        .unwrap();
        let node = NodeId::from_parts(80, 1);

        let mut index = ReverseIndex::default();
        index.insert(node, &[Prerequisite::Area(area)]);

        let query_area = GridArea::new(
            CellKey::new(sheet, 1, 1).unwrap(),
            CellKey::new(sheet, 4, 4).unwrap(),
        )
        .unwrap();
        let mut out = BTreeSet::new();

        let touched_outside = [
            CellKey::new(sheet, 3, 3).unwrap(),
            CellKey::new(sheet, 4, 4).unwrap(),
        ];
        index.dependents_of_cells_in_area(&root, query_area, &touched_outside, &mut out);
        assert!(out.is_empty());

        let touched_inside = [CellKey::new(sheet, 2, 2).unwrap()];
        index.dependents_of_cells_in_area(&root, query_area, &touched_inside, &mut out);
        assert_eq!(out.into_iter().collect::<Vec<_>>(), vec![node]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn node_set_scaling_from_empty_to_one_to_many_is_sorted_and_deduplicated() {
        let mut set = NodeSet::default();
        assert_eq!(set, NodeSet::Empty);

        let n5 = NodeId::from_parts(5, 1);
        let n2 = NodeId::from_parts(2, 1);
        let n8 = NodeId::from_parts(8, 1);

        set.insert(n5);
        assert_eq!(set, NodeSet::One(n5));
        set.insert(n5);
        assert_eq!(set, NodeSet::One(n5));

        set.insert(n2);
        assert_eq!(set, NodeSet::Many(vec![n2, n5]));

        set.insert(n8);
        assert_eq!(set, NodeSet::Many(vec![n2, n5, n8]));
        set.insert(n5);
        assert_eq!(set, NodeSet::Many(vec![n2, n5, n8]));

        Members::take(&mut set, &n2);
        assert_eq!(set, NodeSet::Many(vec![n5, n8]));

        Members::take(&mut set, &n8);
        assert_eq!(set, NodeSet::One(n5));

        Members::take(&mut set, &n5);
        assert_eq!(set, NodeSet::Empty);
    }
}

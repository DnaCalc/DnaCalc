//! The caller-owned engine state: interned node IDs, the formula-node records and the one
//! workbook graph.

use crate::graph::{BlockHasher, Prerequisite, ReverseIndex};
use crate::recalc::{ReadersCache, dirty_closure, live_anchor};
use crate::result::{CacheWithoutFormula, FormulaResult, NotModeled};
use crate::results::{GroupKey, Results};
use crate::spill::{Spill, SpillIndex};
use calc_doc_model::{AuthoredRevision, CellInput, FileCached, ModelRoot};
use calc_fml::{CalcEnvironment, CompiledPlan, FormulaInstance, PlanCache};
use calc_value::{CellKey, GridArea, IdAllocator, NameId, NodeId, NumericMode, SheetId};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::hash::BuildHasherDefault;
use std::sync::Arc;

/// The file a link names, as the workbook states it.
pub(crate) type LinkTarget = (Option<String>, Option<String>);

pub(crate) fn link_target(book: &calc_doc_model::ExternalBook) -> LinkTarget {
    (book.target.clone(), book.absolute_target.clone())
}

/// One formula participant of the graph: its interned ID, the cell it anchors, and what it reads
/// once its plan is bound. It holds no formula text and no value: the authored formula stays in
/// the document model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaNode {
    id: NodeId,
    anchor: CellKey,
    prerequisites: Option<Vec<Prerequisite>>,
    dynamic: Vec<Prerequisite>,
}

impl FormulaNode {
    /// Return the identity of this formula node.
    pub fn id(&self) -> NodeId {
        self.id
    }

    /// The cell whose formula this node is.
    pub fn anchor(&self) -> CellKey {
        self.anchor
    }

    /// What the node reads, or `None` while its formula's plan is not bound: a node adopted from
    /// a snapshot, or added or replaced by an edit, has no prerequisites until
    /// [`EngineState::set_prerequisites`] states them, which [`crate::begin_recalc`] does when it
    /// binds the node's formula. A node whose formula CalcFml refused to compile keeps any
    /// inspected definitions and namespace probes, so a name edit can make it bind again.
    pub fn prerequisites(&self) -> Option<&[Prerequisite]> {
        self.prerequisites.as_deref()
    }

    /// What the node's last calculated evaluation read beyond its placed references: the areas a
    /// reference computed as it ran (INDIRECT's text, OFFSET's result, a spilled range `#` names)
    /// read, and, for an array formula, the cells beside its anchor its result covers or would
    /// cover. They are edges of the one graph like the placed references, so a change to one of
    /// these cells makes the node stale. A node with no published calculation, and one whose
    /// formula an edit replaced, has none.
    pub fn dynamic_prerequisites(&self) -> &[Prerequisite] {
        &self.dynamic
    }
}

/// Why [`EngineState::set_prerequisites`] refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrerequisiteError {
    /// The input snapshot is not at the engine state's revision.
    StaleInputs {
        /// Revision represented by the engine.
        engine: AuthoredRevision,
        /// Revision represented by the inputs.
        inputs: AuthoredRevision,
    },
    /// The node is not live in this state.
    UnknownNode(NodeId),
    /// A name prerequisite no longer exists in the input snapshot.
    UnknownName(NameId),
    /// A prerequisite names a sheet the input snapshot does not hold.
    UnknownSheet(SheetId),
}

impl fmt::Display for PrerequisiteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrerequisiteError::StaleInputs { engine, inputs } => write!(
                f,
                "the input snapshot is at revision {}, the engine state at {}",
                inputs.get(),
                engine.get()
            ),
            PrerequisiteError::UnknownName(id) => {
                write!(f, "the input snapshot holds no name {id:?}")
            }
            PrerequisiteError::UnknownNode(node) => {
                write!(f, "node {node:?} is not live in this engine state")
            }
            PrerequisiteError::UnknownSheet(sheet) => {
                write!(f, "the input snapshot holds no sheet {sheet:?}")
            }
        }
    }
}

impl std::error::Error for PrerequisiteError {}

/// A formula node's bound plan: its compiled plan placed at its anchor, or CalcFml's refusal.
#[derive(Clone, Debug)]
pub(crate) enum Binding {
    Placed(FormulaInstance, ArrayRole),
    Refused(NotModeled),
    /// A cell of a what-if data table (L3, dc-m3u), calculated from the table.
    DataTable(calc_doc_model::DataTable),
}

/// The formula nodes by anchor (dc-dxm): for each sheet whose anchors fill enough of the rectangle
/// around them, a grid over that rectangle, indexed by row and column, so that a range of formula
/// cells is read from consecutive memory; every other anchor in a hash map. Built from the anchors
/// when the state is made and after a structural edit; an anchor added later outside its sheet's
/// grid goes to the map.
///
/// Beside them, every anchor in column order (sheet, column, row), so that the anchors inside a
/// tall area are found by ranging over its columns alone ([`AnchorIndex::in_columns`]): ranging
/// `by_anchor`, in row order, over a whole column met every anchor of every row it spans, and a
/// formula reading a column beside n others' cost time growing with n (dc-f4ueu, `cargo xtask
/// bench --growth`, shape column: n formulas `=ROW()+SUM($D:$D)` took n squared).
#[derive(Debug, Default)]
pub(crate) struct AnchorIndex {
    /// By the sheet's slot: the sheet and its grid.
    grids: Vec<Option<(SheetId, AnchorGrid)>>,
    other: HashMap<CellKey, NodeId, BuildHasherDefault<BlockHasher>>,
    by_column: BTreeMap<(SheetId, u32, u32), NodeId>,
}

#[derive(Debug)]
struct AnchorGrid {
    top: u32,
    left: u32,
    rows: u32,
    columns: u32,
    cells: Vec<Option<NodeId>>,
}

impl AnchorGrid {
    fn position(&self, at: CellKey) -> Option<usize> {
        let (row, column) = (
            at.row().wrapping_sub(self.top),
            at.column().wrapping_sub(self.left),
        );
        (row < self.rows && column < self.columns)
            .then(|| row as usize * self.columns as usize + column as usize)
    }
}

impl AnchorIndex {
    /// The index of `anchors`, with a grid for each sheet whose anchors fill at least a quarter of
    /// their rectangle (plus 4,096 cells of slack) and whose rectangle holds at most 2^24 cells.
    pub(crate) fn build(anchors: &BTreeMap<CellKey, NodeId>) -> Self {
        let mut index = AnchorIndex::default();
        let mut bounds: BTreeMap<SheetId, (u32, u32, u32, u32, usize)> = BTreeMap::new();
        for at in anchors.keys() {
            let entry = bounds
                .entry(at.sheet())
                .or_insert((u32::MAX, u32::MAX, 0, 0, 0));
            entry.0 = entry.0.min(at.row());
            entry.1 = entry.1.min(at.column());
            entry.2 = entry.2.max(at.row());
            entry.3 = entry.3.max(at.column());
            entry.4 += 1;
        }
        for (sheet, (top, left, bottom, right, count)) in bounds {
            let (rows, columns) = (bottom - top + 1, right - left + 1);
            let area = u64::from(rows) * u64::from(columns);
            if area <= 1 << 24 && area <= 4 * count as u64 + 4096 {
                let slot = sheet.slot() as usize;
                if slot >= index.grids.len() {
                    index.grids.resize_with(slot + 1, || None);
                }
                let grid = AnchorGrid {
                    top,
                    left,
                    rows,
                    columns,
                    cells: vec![None; area as usize],
                };
                index.grids[slot] = Some((sheet, grid));
            }
        }
        for (at, node) in anchors {
            index.insert(*at, *node);
        }
        index
    }

    /// The nodes anchored inside `area`, column by column (each column's from top to bottom).
    pub(crate) fn in_columns(&self, area: GridArea) -> impl Iterator<Item = NodeId> + '_ {
        let (sheet, first, last) = (area.sheet(), area.first(), area.last());
        (first.column()..=last.column()).flat_map(move |column| {
            self.by_column
                .range((sheet, column, first.row())..=(sheet, column, last.row()))
                .map(|(_, node)| *node)
        })
    }

    fn grid(&self, sheet: SheetId) -> Option<&AnchorGrid> {
        match self.grids.get(sheet.slot() as usize) {
            Some(Some((held, grid))) if *held == sheet => Some(grid),
            _ => None,
        }
    }

    fn grid_mut(&mut self, sheet: SheetId) -> Option<&mut AnchorGrid> {
        match self.grids.get_mut(sheet.slot() as usize) {
            Some(Some((held, grid))) if *held == sheet => Some(grid),
            _ => None,
        }
    }

    pub(crate) fn get(&self, at: CellKey) -> Option<NodeId> {
        if let Some(grid) = self.grid(at.sheet())
            && let Some(position) = grid.position(at)
        {
            return grid.cells[position];
        }
        self.other.get(&at).copied()
    }

    pub(crate) fn insert(&mut self, at: CellKey, node: NodeId) {
        self.by_column
            .insert((at.sheet(), at.column(), at.row()), node);
        if let Some(grid) = self.grid_mut(at.sheet())
            && let Some(position) = grid.position(at)
        {
            grid.cells[position] = Some(node);
            return;
        }
        self.other.insert(at, node);
    }

    pub(crate) fn remove(&mut self, at: CellKey) {
        self.by_column.remove(&(at.sheet(), at.column(), at.row()));
        if let Some(grid) = self.grid_mut(at.sheet())
            && let Some(position) = grid.position(at)
        {
            grid.cells[position] = None;
            return;
        }
        self.other.remove(&at);
    }
}

/// Each bound node's binding, at the node's slot (dc-dxm: every evaluation looked its node's
/// binding up in a BTreeMap). The methods are the map's that the engine uses.
#[derive(Clone, Debug, Default)]
pub(crate) struct Bindings {
    slots: Vec<Option<(NodeId, Binding)>>,
    /// How many slots hold one.
    held: usize,
    /// Slots whose current binding can spill, in the same order as `iter`.
    /// Range reads inspect these producers rather than every scalar formula.
    spill_slots: BTreeSet<u32>,
    /// Slots whose current binding may call WEEKNUM or ISOWEEKNUM, data tables included (their
    /// cells run other formulas): a pass's WEEKNUM state is known only to a formula alone here.
    week_slots: BTreeSet<u32>,
    /// The formulas that can spill, by column, found on first use and dropped when one changes.
    spill_columns: std::sync::OnceLock<SpillColumns>,
}

/// The formulas that can spill, by sheet and column, each column's from the top.
type SpillColumns = BTreeMap<(SheetId, u32), Vec<(u32, NodeId)>>;

impl Bindings {
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&NodeId, &Binding)> {
        self.slots
            .iter()
            .flatten()
            .map(|(node, binding)| (node, binding))
    }
    pub(crate) fn get(&self, node: &NodeId) -> Option<&Binding> {
        match self.slots.get(node.slot() as usize) {
            Some(Some((held, binding))) if held == node => Some(binding),
            _ => None,
        }
    }

    /// How many formulas fill a spill.
    pub(crate) fn spill_count(&self) -> usize {
        self.spill_slots.len()
    }

    pub(crate) fn spill_iter(&self) -> impl Iterator<Item = (&NodeId, &Binding)> {
        self.spill_slots.iter().map(|slot| {
            let (node, binding) = self.slots[*slot as usize]
                .as_ref()
                .expect("spill slot holds its current binding");
            debug_assert!(matches!(binding, Binding::Placed(_, ArrayRole::Spill)));
            (node, binding)
        })
    }

    /// The formulas whose spill could reach a blank of `region`, in the order of [`Self::spill_iter`]:
    /// in each column up to the region's last, those beside it and the nearest at or above its first
    /// row. One above that never can ([`crate::contract::potential_blank`]): the rectangle it would fill
    /// holds the nearest one's own cell. Each blank read went through every such formula of the
    /// workbook (dc-h25d7.6: 26,000).
    pub(crate) fn spills_reaching(
        &self,
        region: GridArea,
        anchor: impl Fn(NodeId) -> Option<CellKey>,
    ) -> Vec<(NodeId, &Binding)> {
        if self.spill_slots.is_empty() {
            return Vec::new();
        }
        let columns = self.spill_columns.get_or_init(|| {
            let mut columns = SpillColumns::new();
            for (node, _) in self.spill_iter() {
                if let Some(at) = anchor(*node) {
                    columns.entry((at.sheet(), at.column())).or_default().push((at.row(), *node));
                }
            }
            columns.values_mut().for_each(|column| column.sort_unstable());
            columns
        });
        let (sheet, first, last) = (region.sheet(), region.first(), region.last());
        let mut found = Vec::new();
        for (_, column) in columns.range((sheet, 1)..=(sheet, last.column())) {
            let from = column.partition_point(|(row, _)| *row <= first.row()).saturating_sub(1);
            let to = column.partition_point(|(row, _)| *row <= last.row());
            found.extend(column[from.min(to)..to].iter().map(|(_, node)| *node));
        }
        found.sort_unstable_by_key(|node| node.slot());
        found.into_iter().filter_map(|node| Some((node, self.get(&node)?))).collect()
    }

    /// The nodes' anchors moved.
    pub(crate) fn anchors_moved(&mut self) {
        self.spill_columns.take();
    }

    /// Whether `node` is the only bound formula that may call WEEKNUM or ISOWEEKNUM (dc-amhpx),
    /// itself or by a function it is handed to (`=MAP(A1:A3,WEEKNUM)`): no other call of them runs in
    /// its calculation pass. EDATE and EOMONTH of other formulas do not count: they only end a week
    /// start, which leaves the state this formula begins with.
    pub(crate) fn alone_with_week(&self, node: &NodeId) -> bool {
        self.week_slots.len() == 1 && self.week_slots.contains(&node.slot())
    }

    pub(crate) fn contains_key(&self, node: &NodeId) -> bool {
        self.get(node).is_some()
    }

    pub(crate) fn insert(&mut self, node: NodeId, binding: Binding) {
        let slot = node.slot() as usize;
        if slot >= self.slots.len() {
            self.slots.resize_with(slot + 1, || None);
        }
        if matches!(binding, Binding::Placed(_, ArrayRole::Spill)) {
            self.spill_slots.insert(node.slot());
            self.spill_columns.take();
        } else if self.spill_slots.remove(&node.slot()) {
            self.spill_columns.take();
        }
        let week = match &binding {
            Binding::Placed(instance, _) => instance
                .plan()
                .calls()
                .chain(instance.plan().function_values())
                .any(|target| target.uses_context(calc_catalogue::ContextFacility::WeekState)),
            Binding::DataTable(_) => true,
            Binding::Refused(_) => false,
        };
        if week {
            self.week_slots.insert(node.slot());
        } else {
            self.week_slots.remove(&node.slot());
        }
        if self.slots[slot].replace((node, binding)).is_none() {
            self.held += 1;
        }
    }

    pub(crate) fn remove(&mut self, node: &NodeId) {
        if let Some(entry) = self.slots.get_mut(node.slot() as usize)
            && entry.as_ref().is_some_and(|(held, _)| held == node)
        {
            if self.spill_slots.remove(&node.slot()) {
                self.spill_columns.take();
            }
            self.week_slots.remove(&node.slot());
            *entry = None;
            self.held -= 1;
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.held
    }
}

/// How a bound formula's result fills cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrayRole {
    /// A formula that is not an array formula: its result is the one value of its cell.
    Cell,
    /// A legacy array formula of one cell: its cell shows the first element of its result.
    LegacyCell,
    /// A legacy array formula filling this fixed area.
    LegacyFill(GridArea),
    /// A dynamic-array formula: its result spills from its anchor.
    Spill,
}

/// The engine's derived state for one workbook, owned by its caller (plan 3.1): node IDs interned
/// from the cells whose formulas they are, the formula-node records, one graph whose edges may
/// cross sheets, each node's bound plan, and the published generation of formula results. It
/// holds no authored input, no source bytes and no formatting; literal inputs are read through
/// the pages of the immutable snapshot each call borrows.
///
/// A node's ID is issued by the state's own [`IdAllocator`] and keyed by its anchor [`CellKey`],
/// which carries the sheet, so equal rows and columns on two sheets are two nodes. A removed
/// node's ID is released and never equals a later one.
///
/// A node is pending when a change reached it directly: each node of a new state, each node an
/// edit adds or replaces, and each node that reads a cell an edit changes (the dependents of the
/// edit's seeds). A node that reads a pending node's cell, directly or through other nodes, is
/// not pending itself, but its published result is stale all the same: the pending nodes and
/// those readers are the dirty closure, which [`EngineState::stale`] lists and the next
/// recalculation calculates. Only a finished recalculation clears a node from pending, by
/// publishing its result; after a recalculation fails or is refused, the pending nodes stay
/// pending and [`EngineState::stale`] still lists every result it left stale.
#[derive(Debug)]
pub struct EngineState {
    pub(crate) observe_result_differences: bool,
    pub(crate) pivot_results: crate::pivot::PivotResults,
    pub(crate) linked_workbooks: Arc<crate::linked::LinkedWorkbooks>,
    pub(crate) linked_input_version: u64,
    /// The file each link names, by its number: a workbook attached to a link is that file's, and does not
    /// stay when an undo gives the link another one ([`EngineState::rebuilt`]).
    pub(crate) link_targets: BTreeMap<u32, LinkTarget>,
    pub(crate) contract: crate::contract::ContractState,
    /// Nonlocal certificate facets retain conservative validation. Ordinary dependency reads
    /// use the graph's invalidation and publication candidates instead of a workbook scan.
    pub(crate) certificate_watch: BTreeSet<NodeId>,
    /// The file cache a formula had when its recalculation was refused: kept for Save only, as the cell's cache with
    /// its file provenance, and the values its array filled. It is never read as calculated (dc-e6b0j).
    pub(crate) refused_file_caches: BTreeMap<NodeId, (FileCached, Option<Spill>)>,
    /// The formulas an edit has changed an input of since the file's values were read
    /// ([`EngineState::changed_since_opening`]).
    pub(crate) changed_inputs: BTreeSet<NodeId>,
    /// The cells edits have changed while some formula wasn't bound yet.
    pub(crate) early_edits: Vec<GridArea>,
    /// Topic to the nodes whose published result stamp read it (dc-snz.23.2). Entries are added
    /// when a result is published and verified against the current stamp when used, so a node
    /// that no longer reads the topic is dropped lazily and never dirtied.
    pub(crate) rtd_readers: BTreeMap<calc_fml::TopicKey, BTreeSet<NodeId>>,
    pub(crate) certificate_candidates: BTreeSet<NodeId>,
    pub(crate) certificate_context: Option<(u64, u64)>,
    /// The formulas whose published result came about otherwise than the one before, from a held value and
    /// no longer from calculated ones or the reverse: their readers are candidates too.
    pub(crate) origin_changed: BTreeSet<NodeId>,
    revision: AuthoredRevision,
    pub(crate) callables: calc_fml::CallableBindings,
    pub(crate) ids: Option<IdAllocator<NodeId>>,
    pub(crate) destination: crate::contract::ResultDestination,
    tick_sequence: Arc<std::sync::atomic::AtomicU64>,
    view_sequence: Arc<std::sync::atomic::AtomicU64>,
    pub(crate) by_anchor: BTreeMap<CellKey, NodeId>,
    /// The same entries as `by_anchor`, for lookup ([`AnchorIndex`]): [`EngineState::node_at`],
    /// which every read of a formula cell asks, looks here; `by_anchor` keeps them in cell order
    /// for the callers that walk or range over them. Both change together, in
    /// [`EngineState::add_node`], [`EngineState::remove_node`] and [`EngineState::apply_moves`]
    /// alone.
    pub(crate) anchor_index: AnchorIndex,
    /// Node records by ID slot.
    pub(crate) nodes: Vec<Option<FormulaNode>>,
    pub(crate) index: ReverseIndex,
    /// The plans of every formula the state has compiled, one per normal form.
    pub(crate) plans: PlanCache,
    /// Whether formulas bound from now on compile with node spans, so an observer is shown each
    /// node's value ([`crate::ReadObserver::node`], dc-dnbcq.1). Off by default: a traced plan is
    /// its own allocation and no template or cache shares it.
    pub(crate) trace_nodes: bool,
    /// Each bound node's plan; a node without an entry is unbound, and pending.
    pub(crate) bindings: Bindings,
    /// The published generation: each formula cell's result ([`Results`]).
    pub(crate) results: Results,
    /// The nodes a change reached directly; the roots of the dirty closure.
    pub(crate) pending: BTreeSet<NodeId>,
    /// P02 Manual range calculation fulfils its own command but asks the next authorized
    /// calculation that includes these nodes to evaluate them again. This is demand, not an
    /// assertion that the just-published scoped value was computed from changed inputs.
    pub(crate) range_redemand: BTreeSet<NodeId>,
    /// The anchors of nodes removed since the last publication, whose results it removes.
    pub(crate) retired: BTreeSet<CellKey>,
    /// The last tick a recalculation began with; 0 before the first.
    pub(crate) last_tick: u64,
    /// How many recalculations have published.
    pub(crate) generation: u64,
    /// The numeric mode of the last recalculation that published; `None` before the first. Every
    /// node that is not pending was last calculated under it.
    pub(crate) published_mode: Option<NumericMode>,
    /// Whether the last published calculation rounded each result to its cell's number format
    /// (precision as displayed): a new format then needs the formula calculated again, since the
    /// published number no longer holds the digits it would show (dc-c9oeh).
    pub(crate) displayed_precision: bool,
    /// How many edits gave cells another number format: a value rounded to its cell's format before one is not
    /// taken over by a calculation after it.
    pub(crate) format_edits: u64,
    /// The bound nodes whose formulas call a volatile function; every recalculation calculates
    /// them.
    pub(crate) volatile: BTreeSet<NodeId>,
    /// The anchors of the bound formulas whose own text calls SUBTOTAL or AGGREGATE, which those functions
    /// leave out of the ranges they read.
    pub(crate) subtotal_cells: BTreeSet<CellKey>,
    /// The sheet whose filter an edit has just switched off, and whether the calculation of that edit has begun: it
    /// still takes the rows hidden by hand as filtered, and the next one does not ([`Self::filter_goes`]).
    pub(crate) filter_left: Option<(SheetId, bool)>,
    /// The last used column of a sheet that is about to be filtered, its formats included ([`Self::filter_reaches`]).
    pub(crate) filter_reach: Option<(SheetId, u32)>,
    /// The published spills: each array formula's filled cells, by anchor.
    pub(crate) spills: SpillIndex,
    /// The spills of formulas an edit took away: their cells are empty at once, and the next
    /// calculation reports the change.
    pub(crate) released_spills: BTreeMap<CellKey, Spill>,
    /// The spills that the last move of cells brought onto others and left without a place.
    pub(crate) crowded_spills: Vec<Spill>,
    /// Complete imported array images, by the anchor of the original formula instance.
    /// They are never calculated spills or producing invocations.
    pub(crate) cached_arrays: SpillIndex,
    pub(crate) blocked_spills: BTreeMap<CellKey, GridArea>,
    /// The seed RAND, RANDBETWEEN and RANDARRAY draw from, mixed with each recalculation's tick.
    pub(crate) random_seed: u64,
    /// The plan of each formula template compiled ([`calc_fml::reference::template_key`]), per
    /// sheet and form, so a formula whose template was compiled is placed without parsing.
    /// Reuse validates name and callable proofs. Committed name operations collect invalid
    /// old templates before the next bind; unchanged templates keep their plan identities.
    pub(crate) templates:
        HashMap<(SheetId, calc_doc_model::SemanticTemplateKey), Arc<CompiledPlan>>,
    /// A committed name operation asks the next bind to discard invalid old templates.
    /// This flag follows actual edits, including unused names and history restoration.
    pub(crate) name_templates_dirty: bool,
    /// Stable date and locale semantics, apart from the pass clock. `None` refuses the date, time and
    /// number-format functions.
    pub(crate) environment: Option<calc_fml::SemanticEnvironment>,
    pub(crate) clock: Option<f64>,
    pub(crate) volatile_input_version: u64,
    /// The host's facts about the workbook's file, formats and views and the application, which
    /// CELL and INFO read (dc-uar): one snapshot the host gives before each recalculation
    /// ([`EngineState::set_workbook_facts`]). `None` refuses what they would supply.
    pub(crate) workbook_facts: Option<Arc<dyn calc_fml::WorkbookFacts>>,
    /// The formulas the last published recalculation found on a cycle (L3, dc-m3u), and with
    /// iteration off those that read one (dc-10y); every recalculation calculates them again, as
    /// Excel calculates such a cell whenever it calculates (it saves each with `ca="1"`).
    pub(crate) cycle_members: BTreeSet<NodeId>,
    /// Whether the last published calculation ran with iteration on (dc-qyaoq).
    pub(crate) last_calculation_iterated: bool,
    /// The members of `cycle_members` whose evaluation never met the cycle (iteration off): calculated, so
    /// not circular cells to Excel (dc-y2o.1).
    pub(crate) cycle_unmet: BTreeSet<NodeId>,
    /// The saved calculation chain the workbook was opened with, while no formula has been entered,
    /// removed or rebuilt since (dc-y2o.1): Excel names the first circular cell in this order.
    pub(crate) calc_chain: Option<Vec<CellKey>>,
    /// The anchors of the formulas entered since the last publication, in entry order.
    pub(crate) entry_log: Vec<CellKey>,
    /// The cell a host names as the circular reference ([`EngineState::circular_reported`]).
    pub(crate) circular_reported: Option<CellKey>,
    /// The circular cells before the entries since the last command that calculated more than its own entry. Excel names
    /// no circular reference for such an entry until then.
    pub(crate) circular_before_entries: Option<Vec<CellKey>>,
    /// The formula nodes a cell edit added or replaced since their last published result
    /// (dc-10y): with iteration off, such a formula on a circular reference shows 0, where one
    /// that was not entered again keeps its value.
    pub(crate) entered: BTreeSet<NodeId>,
    /// Whether recalculations leave the cells of data tables, and the formulas that read only
    /// through them, uncalculated (L3, dc-m3u): Excel's "Automatic except for data tables".
    pub(crate) tables_deferred: bool,
    /// The tables that keep their values although something they follow from changed ([`crate::table_waits`]).
    pub(crate) table_waits: crate::table_waits::TableWaits,
    /// Counts the changes to the published spills' areas and to the nodes' anchors, which the
    /// readers of a node depend on beside the graph's edges (dc-10d9).
    pub(crate) spill_epoch: u64,
    /// Each node's readers as the last recalculation's ordering found them, kept while nothing
    /// they depend on has changed (dc-10d9, [`ReadersCache`]).
    pub(crate) readers_cache: ReadersCache,
    /// Counts the nodes added, removed and moved (dc-dxm), which the kept readers and order
    /// depend on beside the graph's edges.
    pub(crate) anchor_epoch: u64,
    /// The most reader edges a recalculation's closure may hold before it is refused
    /// ([`crate::recalc::CLOSURE_EDGE_LIMIT`], dc-1nbp.10).
    pub(crate) closure_edge_limit: usize,
    /// How many threads a recalculation may evaluate on (dc-2m0); 1, the default, on one.
    pub(crate) threads: usize,
    /// The fewest formulas a recalculation, and a level of it, must hold to be evaluated on
    /// several threads (dc-2m0).
    pub(crate) parallel_minimum: ParallelMinimum,
}

/// Opaque input/semantic identity for owner operations spanning several tasks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalculationInputVersion {
    environment: u64,
    volatile: u64,
    external: u64,
    linked: u64,
}

/// The fewest formulas a recalculation's first wave, and one of its levels, must hold to be
/// evaluated on several threads (dc-2m0): below them, starting threads costs more than it saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParallelMinimum {
    pub(crate) wave: usize,
    pub(crate) level: usize,
}

impl Default for ParallelMinimum {
    fn default() -> Self {
        ParallelMinimum {
            wave: 1024,
            level: 64,
        }
    }
}

/// What deleted formula cells showed ([`EngineState::deleted_results`]).
#[derive(Clone, Debug, Default)]
pub struct DeletedResults {
    results: Vec<(CellKey, FormulaResult)>,
    spills: Vec<Spill>,
    cached_arrays: Vec<Spill>,
}

impl DeletedResults {
    /// Drops what `engine` still shows at the same cells, so that only what an undo has to bring back is kept.
    pub fn without_shown(mut self, engine: &EngineState) -> Self {
        self.results.retain(|(at, held)| {
            let shown = engine.node_at(*at).and_then(|node| engine.results.of(node));
            shown.is_none_or(|shown| shown.clone().without_stamp() != *held)
        });
        let kept: BTreeSet<CellKey> = self.results.iter().map(|(at, _)| *at).collect();
        for (spills, index) in [(&mut self.spills, &engine.spills), (&mut self.cached_arrays, &engine.cached_arrays)] {
            // A value goes with the cells it fills.
            spills.retain(|spill| {
                index.get(spill.anchor()) != Some(spill) || kept.contains(&spill.anchor())
            });
        }
        self
    }

    fn keep(mut self, wanted: &dyn Fn(CellKey) -> bool) -> Self {
        self.results.retain(|(at, _)| wanted(*at));
        self.spills.retain(|spill| wanted(spill.anchor()));
        self.cached_arrays.retain(|spill| wanted(spill.anchor()));
        self
    }

    /// Only what the formulas in `areas` showed, and those whose spill met one of them.
    pub fn within(self, areas: &[GridArea]) -> Self {
        let meeting: BTreeSet<CellKey> = (self.spills.iter().chain(&self.cached_arrays))
            .filter(|spill| areas.iter().any(|area| area.intersection(spill.area()).is_some()))
            .map(Spill::anchor)
            .collect();
        self.keep(&|at| meeting.contains(&at) || areas.iter().any(|area| area.contains(at)))
    }

    /// Without what the formulas in `areas` showed.
    pub fn outside(self, areas: &[GridArea]) -> Self {
        self.keep(&|at| !areas.iter().any(|area| area.contains(at)))
    }

    /// Adds what `later` says of formulas this says nothing of. `back` gives the cell that each stood in before the
    /// edit between the two.
    pub fn join_later(&mut self, later: Self, back: &dyn Fn(CellKey) -> Option<CellKey>) {
        let held: BTreeSet<CellKey> = self.cells().collect();
        let place = |at| back(at).filter(|at| !held.contains(at));
        self.results.extend(later.results.into_iter().filter_map(|(at, result)| Some((place(at)?, result))));
        for (own, theirs) in [(&mut self.spills, later.spills), (&mut self.cached_arrays, later.cached_arrays)] {
            own.extend(theirs.into_iter().filter_map(|spill| spill.moved_to(place(spill.anchor())?)));
        }
    }

    /// The formula cells it says something of.
    pub fn cells(&self) -> impl Iterator<Item = CellKey> + '_ {
        self.results.iter().map(|(at, _)| *at)
    }
}

/// See [`EngineState::validation`].
pub struct Validation<'a> {
    state: &'a EngineState,
    inputs: &'a ModelRoot,
    progress: crate::read::Progress,
    unsettled: std::cell::OnceCell<HashSet<NodeId>>,
}

impl<'a> Validation<'a> {
    /// The claim of the result at `at`, if it is still up to date ([`EngineState::validated_result`]).
    pub fn result(&self, at: CellKey) -> Option<crate::contract::FreshnessClaim> {
        if self.unsettled().contains(&self.state.node_at(at)?) {
            return None;
        }
        self.state.validated_with(self.inputs, &self.progress, at)
    }

    /// What a new clock or random seed reaches. Its volatile formulas know it at once; the formulas that read
    /// them, directly or through others, are told when the next recalculation begins.
    fn unsettled(&self) -> &HashSet<NodeId> {
        self.unsettled.get_or_init(|| {
            let roots = &self.state.contract.facility_roots;
            if roots.is_empty() || self.inputs.revision() != self.state.revision {
                return HashSet::new();
            }
            crate::recalc::dirty_closure(self.state, self.inputs, roots.clone(), &|node| {
                crate::recalc::invalidation_areas(self.state, self.inputs, node)
            })
            .members()
            .iter()
            .copied()
            .collect()
        })
    }
}

/// What [`EngineState::certificates_in_doubt`] found.
pub(crate) struct CertificatesInDoubt<'a> {
    /// The formulas of which anything may have changed.
    whole: BTreeSet<NodeId>,
    /// Those that read more than cells, such as a name or an empty cell. The cells they read stand unless they are
    /// in `whole` too, so an entry elsewhere does not go through their ranges again.
    beside_cells: Option<&'a BTreeSet<NodeId>>,
}

impl CertificatesInDoubt<'_> {
    /// The live formulas among them that `counts` whose published certificate no longer stands.
    pub(crate) fn fallen(
        &self,
        state: &EngineState,
        inputs: &ModelRoot,
        counts: impl Fn(NodeId) -> bool,
    ) -> BTreeSet<NodeId> {
        let progress = crate::read::Progress::new(0);
        let stamp = |node: NodeId| {
            (counts(node) && state.node(node).is_some())
                .then(|| state.results.of(node).and_then(FormulaResult::stamp))
                .flatten()
        };
        let whole = self.whole.iter().copied().filter(|node| {
            stamp(*node).is_some_and(|stamp| {
                !crate::contract::certificate_valid(state, inputs, &progress, stamp, state.contract.facts)
            })
        });
        let watched = self.beside_cells.into_iter().flatten().copied();
        let beside = watched.filter(|node| {
            !self.whole.contains(node)
                && stamp(*node).is_some_and(|stamp| {
                    !crate::contract::certificate_valid_beside_cells(state, inputs, &progress, stamp)
                })
        });
        whole.chain(beside).collect()
    }
}

/// Where `node`'s result at `at` is stored: with those of the same formula on the same sheet.
fn result_group(bindings: &Bindings, node: NodeId, at: CellKey) -> Option<GroupKey<'_>> {
    let Binding::Placed(instance, role) = bindings.get(&node)? else {
        return None;
    };
    let role = match role {
        ArrayRole::Cell => 0,
        ArrayRole::Spill => 1,
        ArrayRole::LegacyCell | ArrayRole::LegacyFill(_) => return None,
    };
    Some(GroupKey { sheet: at.sheet(), plan: instance.plan(), role })
}

impl EngineState {
    /// Retain bounded result differences with new live publications.
    pub fn observe_result_differences(&mut self) {
        self.observe_result_differences = true;
    }

    /// Borrow the latest materialized pivot results.
    pub fn pivot_results(&self) -> &crate::pivot::PivotResults {
        &self.pivot_results
    }

    /// Return the versions that identify the current calculation inputs.
    pub fn input_version(&self) -> CalculationInputVersion {
        CalculationInputVersion {
            environment: self.contract.environment,
            volatile: self.volatile_input_version,
            external: self.contract.external_inputs,
            linked: self.linked_input_version,
        }
    }
    pub(crate) fn publish_result(&mut self, node: NodeId, at: CellKey, result: FormulaResult) {
        // A reader kept because the value is the same still read how it came about, which may be otherwise now.
        let origin = |result: &FormulaResult| {
            result.stamp().map(|stamp| {
                let reads = &stamp.reads;
                (reads.uses_boundary_cache, reads.uses_imported_cache, reads.legacy_boundary)
            })
        };
        let calculated = |before: &&FormulaResult| matches!(before, FormulaResult::Calculated { .. });
        if self.results.of(node).filter(calculated).is_some_and(|before| origin(before) != origin(&result)) {
            self.origin_changed.insert(node);
        }
        let array = self.cached_arrays.remove(at);
        let watch = result.stamp().is_some_and(|stamp| {
            !stamp.reads.absences.is_empty()
                || !stamp.reads.facts.is_empty()
                || !stamp.reads.names.is_empty()
                || !stamp.reads.callables.is_empty()
                || !stamp.reads.external_inputs.is_empty()
                || stamp.reads.uses_boundary_cache
                || stamp.reads.legacy_boundary
        });
        if watch {
            self.certificate_watch.insert(node);
        } else {
            self.certificate_watch.remove(&node);
        }
        for read in result.rtd_reads() {
            self.rtd_readers
                .entry(read.topic.clone())
                .or_default()
                .insert(node);
        }
        match &result {
            FormulaResult::NotModeled { .. } => {
                // A formula entered since its last publication owns no file cache: the held result is the
                // replaced formula's (rw12 finding 5, dc-iq8o8).
                match self.results.of(node) {
                    Some(FormulaResult::FileCached(cache)) if !self.entered.contains(&node) => {
                        self.refused_file_caches.insert(node, (cache.clone(), array));
                    }
                    // Refused again with no edit in between: the cache the first refusal kept stays (rw13 finding 1).
                    Some(FormulaResult::NotModeled { .. }) if !self.entered.contains(&node) => {}
                    _ => {
                        self.refused_file_caches.remove(&node);
                    }
                }
            }
            _ => {
                self.refused_file_caches.remove(&node);
            }
        }
        self.results.publish(node, at, result, result_group(&self.bindings, node, at));
    }
    /// Physical result rows, distinct from calculation coverage or freshness.
    pub fn result_storage_stats(&self) -> crate::ResultStorageStats {
        self.results.stats()
    }
    /// Regroup retained values by their existing bound plans and remove vacant rows.
    /// The budget bounds inspected index entries, anchors, columns and rows; an insufficient
    /// budget declines before mutation. This never evaluates, certifies or publishes a value.
    pub fn compact_result_storage(
        &mut self,
        max_slots: usize,
    ) -> Option<crate::ResultStorageStats> {
        if !self.results.can_compact(self.by_anchor.len(), max_slots) {
            return None;
        }
        let assignments = self
            .by_anchor
            .iter()
            .map(|(at, node)| (*node, (*at, result_group(&self.bindings, *node, *at))))
            .collect();
        self.results.compact(&assignments);
        Some(self.results.stats())
    }

    pub(crate) fn node_ids(&mut self) -> &mut IdAllocator<NodeId> {
        self.ids
            .as_mut()
            .expect("pinned calculations cannot edit formula membership")
    }
    pub(crate) fn begin_tick(&mut self) {
        self.last_tick = self.allocate_tick();
    }
    /// Calculation passes and direct worksheet-function calls share this owner-issued sequence.
    /// Reserving a sequence does not publish or change the last cell tick.
    pub(crate) fn allocate_tick(&self) -> u64 {
        self.tick_sequence
            .fetch_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |tick| tick.checked_add(1),
            )
            .expect("calculation tick exhausted")
            + 1
    }
    pub(crate) fn advance_view(&mut self) {
        self.generation = self
            .view_sequence
            .fetch_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |view| view.checked_add(1),
            )
            .expect("result view identity exhausted")
            + 1;
    }
    // Only PinnedCalculation can own this state. It exposes no authored mutation API,
    // so the one node allocator stays with the live owner. Immutable plans/values share
    // their payloads; derived graph/result indexes are copied for this explicit save.
    pub(crate) fn snapshot_for_save(&self, save: crate::contract::CommandId) -> Self {
        Self {
            observe_result_differences: false,
            pivot_results: self.pivot_results.clone(),
            linked_workbooks: self.linked_workbooks.clone(),
            link_targets: self.link_targets.clone(),
            linked_input_version: self.linked_input_version,
            contract: self.contract.clone(),
            certificate_watch: self.certificate_watch.clone(),
            refused_file_caches: self.refused_file_caches.clone(),
            changed_inputs: self.changed_inputs.clone(),
            early_edits: self.early_edits.clone(),
            rtd_readers: self.rtd_readers.clone(),
            certificate_candidates: self.certificate_candidates.clone(),
            certificate_context: self.certificate_context,
            origin_changed: self.origin_changed.clone(),
            revision: self.revision,
            callables: self.callables.clone(),
            ids: None,
            destination: crate::contract::ResultDestination::PinnedSave { save },
            tick_sequence: self.tick_sequence.clone(),
            view_sequence: self.view_sequence.clone(),
            by_anchor: self.by_anchor.clone(),
            anchor_index: AnchorIndex::build(&self.by_anchor),
            nodes: self.nodes.clone(),
            index: self.index.clone(),
            plans: self.plans.clone(),
            trace_nodes: self.trace_nodes,
            bindings: self.bindings.clone(),
            results: self.results.clone(),
            pending: self.pending.clone(),
            range_redemand: self.range_redemand.clone(),
            retired: self.retired.clone(),
            last_tick: self.last_tick,
            generation: self.generation,
            published_mode: self.published_mode.clone(),
            displayed_precision: self.displayed_precision,
            format_edits: self.format_edits,
            volatile: self.volatile.clone(),
            subtotal_cells: self.subtotal_cells.clone(),
            filter_left: self.filter_left,
            filter_reach: self.filter_reach,
            spills: self.spills.clone(),
            released_spills: self.released_spills.clone(),
            crowded_spills: self.crowded_spills.clone(),
            cached_arrays: self.cached_arrays.clone(),
            blocked_spills: self.blocked_spills.clone(),
            random_seed: self.random_seed,
            templates: self.templates.clone(),
            name_templates_dirty: self.name_templates_dirty,
            environment: self.environment,
            clock: self.clock,
            volatile_input_version: self.volatile_input_version,
            workbook_facts: self.workbook_facts.clone(),
            cycle_members: self.cycle_members.clone(),
            last_calculation_iterated: self.last_calculation_iterated,
            cycle_unmet: self.cycle_unmet.clone(),
            calc_chain: self.calc_chain.clone(),
            entry_log: self.entry_log.clone(),
            circular_reported: self.circular_reported,
            circular_before_entries: self.circular_before_entries.clone(),
            entered: self.entered.clone(),
            tables_deferred: self.tables_deferred,
            table_waits: self.table_waits.clone(),
            spill_epoch: self.spill_epoch,
            readers_cache: ReadersCache::default(),
            anchor_epoch: self.anchor_epoch,
            closure_edge_limit: self.closure_edge_limit,
            threads: self.threads,
            parallel_minimum: self.parallel_minimum,
        }
    }

    /// Publish binding metadata only. Executable owners remain on the serial host/command.
    /// Positive and negative callable watches rebind only consumers of changed entries.
    pub fn set_callable_bindings(&mut self, inputs: &ModelRoot, next: calc_fml::CallableBindings) {
        if self.callables == next {
            return;
        }
        // The functions that every workbook has come first. They say nothing of the others, whose saved values stay.
        let first = self.callables.is_empty();
        let affected: BTreeSet<_> = self
            .bindings
            .iter()
            .filter_map(|(node, binding)| {
                let changed = match binding {
                    Binding::Placed(instance, _) => instance
                        .plan()
                        .callable_bindings()
                        .iter()
                        .any(|proof| !next.validates(proof)),
                    Binding::Refused(NotModeled::Compile(
                        calc_fml::CompileError::NotModelled {
                            gap: calc_fml::Gap::UnknownFunction { spelling },
                            ..
                        },
                    )) => !first || next.contains(spelling),
                    _ => false,
                };
                (changed
                    || self
                        .results
                        .of(*node)
                        .and_then(FormulaResult::stamp)
                        .is_some_and(|stamp| {
                            stamp
                                .reads
                                .callables
                                .iter()
                                .any(|proof| !next.validates(proof))
                        }))
                .then_some(*node)
            })
            .collect();
        let dirty = crate::recalc::dirty_closure(self, inputs, affected.clone(), &|node| {
            crate::recalc::invalidation_areas(self, inputs, node)
        })
        .members()
        .to_vec();
        for node in affected {
            self.rebind_names(node);
        }
        self.contract.invalidate(dirty);
        self.templates.retain(|_, plan| {
            plan.callable_bindings()
                .iter()
                .all(|proof| next.validates(proof))
        });
        self.callables = next;
    }

    /// An RTD event advances the next command's input cut. It is neither an authored cell edit
    /// nor an async return, and never supplies a formula result directly. Only the formulas whose
    /// published stamp read `topic` are dirtied (dc-snz.23.2): the reverse index names them, and
    /// each is checked against its current stamp before it counts.
    ///
    /// `connected_by` is the work whose step made the connection, for the value the connection's own
    /// ConnectData returned: the evaluation already read exactly that value, so it is not a new epoch
    /// for volatile cells, and a formula that the work has yet to calculate, or calculated with that
    /// value, is not dirtied by it again. Every other admission (a RefreshData value, a retirement)
    /// is a new epoch.
    pub fn invalidate_rtd_topic(
        &mut self,
        inputs: &ModelRoot,
        topic: &calc_fml::TopicKey,
        lease: calc_fml::RtdLease,
        sequence: u64,
        connected_by: Option<&crate::RecalcWork>,
    ) {
        let readers = self.rtd_readers.get(topic).cloned().unwrap_or_default();
        let (live, gone): (BTreeSet<_>, BTreeSet<_>) = readers.into_iter().partition(|node| {
            self.results
                .of(*node)
                .is_some_and(|result| result.rtd_reads().iter().any(|read| &read.topic == topic))
        });
        if !gone.is_empty() {
            if let Some(held) = self.rtd_readers.get_mut(topic) {
                held.retain(|node| !gone.contains(node));
                if held.is_empty() {
                    self.rtd_readers.remove(topic);
                }
            }
        }
        let mut roots = live;
        if let Some(work) = connected_by {
            roots.retain(|node| !work.reads_as_admitted(*node, topic, lease, sequence));
        }
        let dirty = crate::recalc::dirty_closure(self, inputs, roots.clone(), &|n| {
            crate::recalc::invalidation_areas(self, inputs, n)
        })
        .members()
        .to_vec();
        self.pending.extend(roots);
        self.contract.invalidate(dirty);
        self.contract
            .external_versions
            .insert(topic.clone(), (lease, sequence));
        self.contract.external_inputs = self
            .contract
            .external_inputs
            .checked_add(1)
            .expect("external input epoch exhausted");
        if connected_by.is_some() {
            return;
        }
        self.volatile_input_version = self
            .volatile_input_version
            .checked_add(1)
            .expect("external input epoch exhausted");
        // The new epoch ends every volatile result's certificate (Excel recalculates volatile
        // cells with each RTD refresh: an unrelated NOW cell changed with both refreshes, ww9).
        // Schedule them as a clock change does, so no clean result keeps a stale certificate
        // (dc-5rwgm: a clean volatile cell failed the next recalculation's certificate check).
        self.pending.extend(self.volatile.iter().copied());
        self.contract.invalidate(self.volatile.iter().copied());
        self.contract
            .facility_roots
            .extend(self.volatile.iter().copied());
    }

    /// Whether a published result read this connection of `topic`.
    pub fn reads_rtd_topic(&self, topic: &calc_fml::TopicKey, lease: calc_fml::RtdLease) -> bool {
        self.rtd_readers.get(topic).is_some_and(|readers| {
            readers.iter().any(|node| {
                self.results
                    .of(*node)
                    .is_some_and(|result| result.rtd_reads().iter().any(|read| read.topic == *topic && read.lease == lease))
            })
        })
    }

    /// The state of the snapshot `inputs`, at its revision: one unbound, pending node for each
    /// formula cell, its ID issued in sheet order and then in row-major order, read through the
    /// snapshot's pages. Literal cells get no node and nothing of them is copied. No result is
    /// published until the first recalculation, which calculates every node.
    pub fn new(inputs: &ModelRoot) -> Self {
        let mut state = EngineState {
            observe_result_differences: false,
            pivot_results: Default::default(),
            linked_workbooks: Default::default(),
            linked_input_version: 0,
            link_targets: inputs
                .definitions()
                .external_books()
                .map(|(number, book)| (number, link_target(book)))
                .collect(),
            contract: crate::contract::ContractState::new(),
            certificate_watch: BTreeSet::new(),
            refused_file_caches: BTreeMap::new(),
            changed_inputs: BTreeSet::new(),
            early_edits: Vec::new(),
            rtd_readers: BTreeMap::new(),
            certificate_candidates: BTreeSet::new(),
            certificate_context: None,
            origin_changed: BTreeSet::new(),
            callables: calc_fml::CallableBindings::default(),
            revision: inputs.revision(),
            ids: Some(IdAllocator::new()),
            destination: crate::contract::ResultDestination::Live,
            tick_sequence: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            view_sequence: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            by_anchor: BTreeMap::new(),
            anchor_index: AnchorIndex::default(),
            nodes: Vec::new(),
            index: ReverseIndex::default(),
            plans: PlanCache::new(),
            trace_nodes: false,
            bindings: Bindings::default(),
            results: Results::default(),
            pending: BTreeSet::new(),
            range_redemand: BTreeSet::new(),
            retired: BTreeSet::new(),
            last_tick: 0,
            generation: 0,
            published_mode: None,
            displayed_precision: false,
            format_edits: 0,
            entered: BTreeSet::new(),
            volatile: BTreeSet::new(),
            subtotal_cells: BTreeSet::new(),
            filter_left: None,
            filter_reach: None,
            spills: SpillIndex::default(),
            released_spills: BTreeMap::new(),
            crowded_spills: Vec::new(),
            cached_arrays: SpillIndex::default(),
            blocked_spills: BTreeMap::new(),
            random_seed: 0,
            templates: HashMap::new(),
            name_templates_dirty: false,
            environment: None,
            clock: None,
            volatile_input_version: 0,
            workbook_facts: None,
            cycle_members: BTreeSet::new(),
            last_calculation_iterated: false,
            cycle_unmet: BTreeSet::new(),
            calc_chain: None,
            entry_log: Vec::new(),
            circular_reported: None,
            circular_before_entries: None,
            tables_deferred: false,
            table_waits: Default::default(),
            spill_epoch: 0,
            readers_cache: ReadersCache::default(),
            anchor_epoch: 0,
            closure_edge_limit: crate::recalc::CLOSURE_EDGE_LIMIT,
            threads: 1,
            parallel_minimum: ParallelMinimum::default(),
        };
        for sheet in inputs.sheets() {
            for (at, input) in inputs.sheet_cells(sheet.id()).into_iter().flatten() {
                if let CellInput::Formula(_) = input {
                    let id = issue_node_id(state.node_ids());
                    state.record_node(id, at);
                    state.pending.insert(id);
                }
            }
        }
        // L3 (dc-m3u): each cell of a what-if data table is a node, calculated from its table.
        for table in inputs.definitions().data_tables() {
            let area = table.area();
            for row in area.first().row()..=area.last().row() {
                for column in area.first().column()..=area.last().column() {
                    let at = CellKey::new(area.sheet(), row, column)
                        .expect("a cell of the table's area");
                    if state.by_anchor.contains_key(&at)
                        || matches!(inputs.cell(at), Some(CellInput::Formula(_)))
                    {
                        continue;
                    }
                    let id = issue_node_id(state.node_ids());
                    state.record_node(id, at);
                    state.pending.insert(id);
                }
            }
        }
        state.anchor_index = AnchorIndex::build(&state.by_anchor);
        if crate::pivot::has_output(inputs.definitions().pivots()) {
            state.pivot_results = crate::pivot::calculate(
                inputs.definitions().pivots(),
                crate::CalcTick::new(state.allocate_tick()),
            );
        }
        state
    }

    /// Whether recalculations leave the cells of what-if data tables, and the formulas that read
    /// only through them, uncalculated: Excel's "Automatic except for data tables", which a host
    /// sets until a recalculation is asked for (L3, dc-m3u). Those nodes stay pending.
    pub fn set_tables_deferred(&mut self, deferred: bool) {
        self.tables_deferred = deferred;
    }

    /// Whether a recalculation of the workbook would calculate anything: a pending node or one
    /// whose latest requirement no calculation has met, other than a data table's cell while
    /// tables are deferred ([`EngineState::set_tables_deferred`]). An edit makes only its direct
    /// readers pending and requires everything they reach, so a calculation of one sheet or range
    /// can leave a cell outside it required and not pending (dc-ubtbx). What Excel reports as
    /// Application.CalculationState is [`EngineState::needs_recalc_for_state`].
    pub fn needs_recalc(&self, inputs: &ModelRoot) -> bool {
        let required = self.contract.demanded.iter();
        self.pending.iter().chain(required).chain(&self.range_redemand).any(|node| {
            !self.node(*node).is_some_and(|record| self.table_cell_waits(inputs, *node, record.anchor()))
        })
    }

    /// Whether the node `node` at `at` is a cell of a what-if table that the next recalculation leaves as it is:
    /// tables are deferred, or what changed does not reach this one ([`crate::table_waits`]).
    pub(crate) fn table_cell_waits(&self, inputs: &ModelRoot, node: NodeId, at: CellKey) -> bool {
        self.table_waits.keeps(node) || self.tables_deferred && crate::data_table::is_table_cell(inputs, at)
    }

    /// [`EngineState::needs_recalc`] for more than the formulas that call a volatile function, which a new clock alone
    /// makes pending.
    pub fn needs_recalc_beyond_volatile(&self) -> bool {
        let required = self.pending.iter().chain(self.contract.demanded.iter()).chain(&self.range_redemand);
        required.into_iter().any(|node| !self.volatile.contains(node) && !self.table_waits.keeps(*node))
    }

    /// Whether a formula's shown value waits for a calculation, one that has been asked for or not: also a data
    /// table's cell while tables are deferred, and a reader outside a calculation's sheet or range. The cells of a
    /// circular reference and their readers do not count, which every calculation calculates again.
    pub fn formulas_wait(&self) -> bool {
        let waiting = self.pending.iter().chain(self.contract.demanded.iter()).chain(&self.range_redemand);
        waiting.into_iter().any(|node| {
            !self.cycle_members.contains(node) && !self.table_waits.keeps(*node) && self.node(*node).is_some()
        })
    }

    /// Whether every calculation has something to calculate, whatever was edited: a formula that reads a volatile
    /// function, or a cycle while iteration is on.
    pub fn always_calculates(&self, inputs: &ModelRoot) -> bool {
        !self.volatile.is_empty() || inputs.definitions().iteration().enabled() && !self.cycle_members.is_empty()
    }

    /// [`EngineState::needs_recalc`] for Application.CalculationState (dc-x8do8): after a calculation
    /// with iteration off, the cycle members and their readers (the cells Excel calculates whenever it
    /// calculates) are pending without making Excel report xlPending, whether after an edit or after
    /// switching iteration on (Excel 16.0.20625.20108, manual-iteration states 17-20).
    pub fn needs_recalc_for_state(&self, inputs: &ModelRoot) -> bool {
        let ignored = !self.last_calculation_iterated;
        self.pending.iter().chain(&self.range_redemand).any(|node| {
            !(ignored && self.cycle_members.contains(node))
                && !self.node(*node).is_some_and(|record| self.table_cell_waits(inputs, *node, record.anchor()))
        })
    }

    /// The state of an opened file's snapshot, as [`EngineState::new`] makes it, with the results
    /// the file cached for its formulas published as [`FormulaResult::FileCached`]. A cache is
    /// never counts as calculated: qualified boundary reads can consume it while every node
    /// stays pending. Array-child caches are accepted only inside their declared array; only
    /// complete images can supply boundary reads. Other caches without a formula are refused.
    pub fn with_file_caches(
        inputs: &ModelRoot,
        caches: impl IntoIterator<Item = (CellKey, FileCached)>,
    ) -> Result<Self, CacheWithoutFormula> {
        let mut state = EngineState::new(inputs);
        let mut children = BTreeMap::new();
        for (at, cache) in caches {
            if let Some(node) = state.node_at(at) {
                state
                    .results
                    .publish(node, at, FormulaResult::FileCached(cache), None);
            } else if inputs.cell(at).is_none()
                && inputs.definitions().unloaded(at).is_none()
                && inputs.definitions().array_containing(at).is_some()
            {
                children.insert(at, cache);
            } else {
                return Err(CacheWithoutFormula { at });
            }
        }
        for array in inputs.definitions().arrays() {
            let at = array.anchor();
            let Some(node) = state.node_at(at) else {
                continue;
            };
            let Some(FormulaResult::FileCached(anchor)) = state.results.of(node) else {
                continue;
            };
            let mut values = BTreeMap::new();
            values.insert(at, anchor.value().to_value());
            for (&cell, cache) in children.range(array.area().first()..=array.area().last()) {
                if array.area().contains(cell) && cache.source() == anchor.source() {
                    values.insert(cell, cache.value().to_value());
                }
            }
            if values.len() as u64 == array.area().cell_count() {
                let shape = calc_value::ArrayShape {
                    rows: array.area().row_count() as usize,
                    cols: array.area().column_count() as usize,
                };
                let values = calc_value::CalcArray::new(shape, values.into_values().collect())
                    .expect("one cached value per array cell");
                state.cached_arrays.insert(crate::spill::cached_spill(
                    array.area(),
                    values,
                    matches!(array.kind(), calc_doc_model::ArrayKind::Legacy),
                ));
            }
        }
        Ok(state)
    }

    /// How many threads a recalculation may evaluate its formulas on (dc-2m0): at least 1. On
    /// wasm32 every recalculation runs on one thread whatever this says; elsewhere a
    /// recalculation runs on several only when nothing in it depends on the order of evaluation
    /// beyond its values (see `recalc.rs`, module `parallel`), and publishes the values the
    /// one-thread route would.
    pub fn set_threads(&mut self, threads: usize) {
        self.threads = threads.max(1);
    }

    /// Return the configured calculation thread count.
    pub fn threads(&self) -> usize {
        self.threads
    }

    /// Sets the fewest formulas a recalculation must hold to be evaluated on several threads, and
    /// the fewest a level of it must (default 1,024 and 64; at least 1). It changes no value, only
    /// where threads are used; the tests set it to 1 so that small workbooks take the parallel
    /// route.
    pub fn set_parallel_minimum(&mut self, wave: usize, level: usize) {
        self.parallel_minimum = ParallelMinimum {
            wave: wave.max(1),
            level: level.max(1),
        };
    }

    /// The authored revision the graph matches.
    pub fn revision(&self) -> AuthoredRevision {
        self.revision
    }

    /// The node whose formula is in the cell `at`.
    pub fn node_at(&self, at: CellKey) -> Option<NodeId> {
        self.anchor_index.get(at)
    }

    /// The record of a live node.
    pub fn node(&self, id: NodeId) -> Option<&FormulaNode> {
        self.nodes
            .get(id.slot() as usize)
            .and_then(Option::as_ref)
            .filter(|node| node.id == id)
    }

    /// Every node, in the order of their anchors (sheet ID, then row, then column).
    pub fn nodes(&self) -> impl Iterator<Item = &FormulaNode> {
        self.by_anchor.values().filter_map(|id| self.node(*id))
    }

    /// Return the number of formula nodes currently in the graph.
    pub fn node_count(&self) -> usize {
        self.by_anchor.len()
    }

    /// Whether any bound formula calls a registered function (an add-in, VBA or a host route such as
    /// the fetch route). A scratch evaluation of such a workbook would call providers as a side effect.
    pub fn has_user_calls(&self) -> bool {
        self.bindings
            .iter()
            .any(|(_, binding)| matches!(binding, Binding::Placed(instance, _) if instance.plan().has_user_calls()))
    }

    /// The formula cells the last published recalculation found on a circular reference, in
    /// cell order (dc-y2o.1): Excel's list follows evaluation, not the reference graph, so with
    /// iteration off a cell on a cycle of references whose evaluation never met it
    /// (`=IF(C1>5,I1+1,7)` in I1 with C1 = 1) is not listed (Q20); those listed are held by the
    /// circular-reference rule: on a cycle, or reading one. A host warns of a circular reference while this is not empty.
    pub fn circular_cells(&self) -> Vec<CellKey> {
        let mut cells: Vec<CellKey> = self
            .cycle_members
            .iter()
            .filter(|node| self.node(**node).is_some() && !self.cycle_unmet.contains(node))
            .map(|node| crate::recalc::live_anchor(self, *node))
            .collect();
        cells.sort();
        cells
    }

    /// Whether the last calculation ran with iteration on and cycles stand: Excel then reports
    /// `Application.CalculationState` 2 (xlPending) after every calculation, until a calculation
    /// with iteration off (excel.json of the manual-iteration, iteration and iteration-reader
    /// cases; dc-qyaoq).
    pub fn iterated_cycles_pending(&self) -> bool {
        self.last_calculation_iterated && !self.cycle_members.is_empty()
    }

    /// Gives the saved calculation chain the workbook opened with, cells in chain order (dc-y2o.1).
    /// Until a formula is entered or removed, or the bindings are rebuilt, the circular cell
    /// Excel reports is the first of the chain that the circular-reference rule holds
    /// (Worksheet.CircularReference after opening tests/fixtures/dc_y2o: J1, the first of the
    /// saved chain I1 H2 H1 J1 K1 ... that is circular and not merely listed). Call it before the
    /// first recalculation.
    pub fn set_calc_chain(&mut self, chain: Vec<CellKey>) {
        self.calc_chain = Some(chain);
    }

    /// The cell Excel reports as the circular reference (Worksheet.CircularReference, dc-y2o.1), of
    /// [`EngineState::circular_cells`]: after an entry closes a cycle, the caller of the repeated
    /// read for a direct reference ring as observed in Q19/Q23, or the entered cell; while the
    /// chosen cell stays circular, that cell; at first, the first circular cell the rule
    /// holds in the saved chain's order; otherwise the first in cell order. `None` without one, and
    /// after a calculation with iteration on (Excel 16.0.20625, dc-6c98a).
    pub fn circular_reported(&self) -> Option<CellKey> {
        let named = self.circular_reported.filter(|_| !self.last_calculation_iterated)?;
        let stands = self.node_at(named).is_some_and(|node| self.cycle_members.contains(&node));
        // An edit under Manual calculation can take the formula away before the next calculation chooses again.
        if stands { Some(named) } else { self.circular_cells().first().copied() }
    }

    /// Whether formulas bound from now on are traced (dc-dnbcq.1): their evaluation shows the
    /// observer each node with its value ([`crate::ReadObserver::node`]). Formulas already bound
    /// keep their plans. Set it before the first `begin_recalc` that binds them.
    pub fn set_node_tracing(&mut self, on: bool) {
        self.trace_nodes = on;
    }

    /// Sets the most reader edges a recalculation's dependency closure may hold; past it
    /// `begin_recalc` refuses (dc-1nbp.10). The default is some 1 GiB of node IDs.
    pub fn set_closure_edge_limit(&mut self, limit: usize) {
        self.closure_edge_limit = limit;
    }

    /// The published result of the formula cell `at`.
    pub fn result(&self, at: CellKey) -> Option<&FormulaResult> {
        match self.node_at(at) {
            Some(node) => self.result_of(node, at),
            None => self.results.orphan(at),
        }
    }

    /// The published result of the live node `node`, whose anchor is `at`: its own, or else the
    /// result a removed node left at the cell.
    pub(crate) fn result_of(&self, node: NodeId, at: CellKey) -> Option<&FormulaResult> {
        self.results.of(node).or_else(|| self.results.orphan(at))
    }

    /// Every published result, in the order of the cells (sheet ID, then row, then column).
    pub fn results(&self) -> impl Iterator<Item = (CellKey, &FormulaResult)> {
        let mut all: Vec<(CellKey, &FormulaResult)> = self
            .results
            .live()
            .filter_map(|(node, result)| Some((self.node(node)?.anchor(), result)))
            .chain(self.results.orphans())
            .collect();
        all.sort_unstable_by_key(|(at, _)| *at);
        all.into_iter()
    }

    /// The nodes a change reached directly, in ID order: each node of a new state, each node an
    /// edit added or replaced, and each node that reads a cell an edit changed. The nodes that
    /// read them are not listed here; [`EngineState::stale`] lists the whole dirty closure.
    pub fn pending(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.pending.iter().copied()
    }

    /// The formula cells whose published result is stale, in the order of the cells (sheet ID,
    /// then row, then column): the anchors of the pending nodes and of every node that reads one
    /// of them (through a placed reference, a dynamic prerequisite or a cell of its spill),
    /// directly or through other nodes. The next recalculation under the published generation's
    /// numeric mode calculates these and also every formula that calls a volatile function, with
    /// its readers: a volatile formula's published result is not stale for that, it is only
    /// calculated again ([`EngineState::is_volatile`]). After a recalculation fails or
    /// is refused nothing of it was published, so this lists every result it left stale. `None`
    /// when `inputs` is not at the state's revision: a span's sheets are read from the
    /// snapshot's sheet order.
    pub fn stale(&self, inputs: &ModelRoot) -> Option<Vec<CellKey>> {
        if inputs.revision() != self.revision {
            return None;
        }
        if self.pending.len() == self.by_anchor.len() {
            // Every live node is already a root. There are no more readers to discover.
            let mut cells: Vec<_> = self
                .by_anchor
                .keys()
                .chain(&self.retired)
                .copied()
                .collect();
            if !self.retired.is_empty() {
                cells.sort();
            }
            return Some(cells);
        }
        // A pending dynamic array's next result may spill anywhere below and right of its anchor,
        // past the area it last filled, so every formula reading a cell there may read it: those
        // readers are stale too, until the recalculation settles the spill.
        let areas = |node| crate::recalc::invalidation_areas(self, inputs, node);
        let mut pending = self.pending.clone();
        let outdated = self.outdated_results(inputs);
        debug_assert_eq!(outdated, self.outdated_results_of_all(inputs), "the candidates cover every outdated result");
        pending.extend(outdated);
        pending.retain(|node| !self.table_waits.keeps(*node));
        let mut cells: Vec<CellKey> = dirty_closure(self, inputs, pending, &areas)
            .members()
            .iter()
            .copied()
            .map(|node| live_anchor(self, node))
            .collect();
        // Removed anchors still own their previous spill until publication removes it. Their
        // followers must show stale provenance rather than an orphan's calculated value.
        cells.extend(self.retired.iter().copied());
        cells.sort();
        Some(cells)
    }

    /// The formulas whose certificate has to be looked at before their result counts as current: what changed since
    /// the last look can reach no other. Everything after the workbook's environment or bindings changed.
    pub(crate) fn certificates_in_doubt(&self, inputs: &ModelRoot) -> CertificatesInDoubt<'_> {
        if self.certificate_context != Some((self.contract.environment, self.contract.bindings)) {
            return CertificatesInDoubt {
                whole: self.nodes().map(|node| node.id()).collect(),
                beside_cells: None,
            };
        }
        let mut whole = self.certificate_candidates.clone();
        let mut roots = self.contract.facility_roots.clone();
        roots.extend(&self.origin_changed);
        roots.retain(|node| self.node(*node).is_some());
        if !roots.is_empty() {
            let areas = |node| crate::recalc::invalidation_areas(self, inputs, node);
            whole.extend(dirty_closure(self, inputs, roots, &areas).members());
        }
        CertificatesInDoubt { whole, beside_cells: Some(&self.certificate_watch) }
    }

    /// The formulas whose published result was certified and no longer stands: required again since, or something
    /// they read has changed.
    fn outdated_results(&self, inputs: &ModelRoot) -> BTreeSet<NodeId> {
        let mut doubt = self.certificates_in_doubt(inputs);
        doubt.whole.extend(self.contract.demanded.iter());
        doubt.fallen(self, inputs, |_| true)
    }

    /// [`Self::outdated_results`] from a look at every formula, to compare with.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    fn outdated_results_of_all(&self, inputs: &ModelRoot) -> BTreeSet<NodeId> {
        let whole = self.nodes().map(|node| node.id()).collect();
        CertificatesInDoubt { whole, beside_cells: None }.fallen(self, inputs, |_| true)
    }

    /// The bound plan of a live node: its compiled plan, shared through the state's plan cache
    /// with every formula of the same normal form, placed at its anchor. `None` while the node is
    /// unbound, and when CalcFml refused to compile its formula. A node is bound once, by the
    /// first [`crate::begin_recalc`] that accepts the snapshot after the node was added or
    /// replaced, and keeps its plan until an edit replaces or removes its formula.
    pub fn instance(&self, node: NodeId) -> Option<&FormulaInstance> {
        self.node(node)?;
        match self.bindings.get(&node)? {
            Binding::Placed(instance, _) => Some(instance),
            Binding::Refused(_) | Binding::DataTable(_) => None,
        }
    }

    /// Whether a live, bound node's formula calls a volatile function, so that every
    /// recalculation calculates it (see [`calc_fml::CompiledPlan::volatile`]).
    pub fn is_volatile(&self, node: NodeId) -> bool {
        self.volatile.contains(&node)
    }

    /// The formula cells every recalculation calculates: the volatile ones and all that read them, which is what
    /// Excel marks with `ca` in a file (docs/architecture/VOLATILITY.md, X6 and X7), in cell order. `None` when
    /// `inputs` is not at the state's revision.
    pub fn volatile_cone(&self, inputs: &ModelRoot) -> Option<Vec<CellKey>> {
        if inputs.revision() != self.revision {
            return None;
        }
        if self.volatile.is_empty() {
            return Some(Vec::new());
        }
        let roots: BTreeSet<NodeId> = self.volatile.iter().copied().collect();
        // The closure also holds arrays that only stand where a volatile spill could grow. The mark is for readers.
        let reached: BTreeSet<CellKey> = crate::recalc::cone_closure(self, inputs, &roots)
            .members()
            .iter()
            .map(|&node| live_anchor(self, node))
            .collect();
        let mut waiting: Vec<CellKey> = roots.iter().map(|&node| live_anchor(self, node)).collect();
        let mut cells: BTreeSet<CellKey> = waiting.iter().copied().collect();
        while let Some(at) = waiting.pop() {
            let area = self.spill(at).map_or(GridArea::cell(at), Spill::area);
            for reader in self.readers_of_area(inputs, area) {
                if reached.contains(&reader) && cells.insert(reader) {
                    waiting.push(reader);
                }
            }
        }
        Some(cells.into_iter().collect())
    }

    /// The attempted extent of the last published blocked spill. Callers must check that its result is current.
    pub fn blocked_spill_area(&self, anchor: CellKey) -> Option<GridArea> {
        self.blocked_spills.get(&anchor).copied()
    }

    /// The published spill of the array formula anchored at `anchor`; absent for a scalar or blocked array.
    pub fn spill(&self, anchor: CellKey) -> Option<&Spill> {
        self.spills.get(anchor)
    }

    /// The anchors of the arrays that spill over a cell of `area`, their own cell included, by their
    /// published result or, until they are calculated, by the values their file held.
    pub fn spill_anchors_meeting(&self, area: GridArea) -> Vec<CellKey> {
        let cached = self.cached_arrays.iter().filter(|spill| spill.area().intersection(area).is_some());
        self.spills
            .meeting(area)
            .into_iter()
            .chain(cached)
            .filter(|spill| !spill.is_fixed() && spill.area().first() != spill.area().last())
            .map(Spill::anchor)
            .collect()
    }

    /// The published spill whose filled cells include `at`.
    pub fn spill_covering(&self, at: CellKey) -> Option<&Spill> {
        self.spills.covering(at)
    }

    /// The values the file held for the array formula anchored at `anchor`, until the formula is calculated. They
    /// move with it.
    pub fn cached_array(&self, anchor: CellKey) -> Option<&Spill> {
        self.cached_arrays.get(anchor)
    }

    /// The spills that the last move of cells brought onto others and left without a place, where they would stand.
    pub fn crowded_spills(&self) -> impl Iterator<Item = &Spill> {
        self.crowded_spills.iter()
    }

    /// The spills that are on the sheet now: the published ones and, of the array formulas not calculated since the
    /// workbook was opened, those the file held.
    pub fn standing_spills(&self) -> impl Iterator<Item = &Spill> {
        self.spills.iter().chain(self.cached_arrays.iter())
    }

    /// Every array formula's values the file held, as [`Self::cached_array`].
    pub fn cached_arrays(&self) -> impl Iterator<Item = &Spill> {
        self.cached_arrays.iter()
    }

    /// The values the file held for an array formula whose cells include `at`, as [`Self::cached_array`].
    /// Deleting rows leaves them at full size, where the array's declared range shrinks.
    pub fn cached_array_covering(&self, at: CellKey) -> Option<&Spill> {
        self.cached_arrays.covering(at)
    }

    /// A held cache owned by the current formula node, excluding re-entry and orphaned
    /// results. It can be stale or imported; this grants no calculation or freshness proof.
    pub fn permitted_cache(&self, at: CellKey) -> Option<&FormulaResult> {
        let node = self.node_at(at)?;
        if self.entered.contains(&node) {
            return None;
        }
        match self.results.of(node)? {
            result @ (FormulaResult::Calculated { .. } | FormulaResult::FileCached(_)) => {
                Some(result)
            }
            FormulaResult::NotModeled { .. } => None,
        }
    }

    /// The file cache of a formula whose recalculation was refused, for Save: Excel saves such a workbook, and the
    /// cell keeps the value its file held, with its file provenance (dc-e6b0j).
    pub fn refused_file_cache(&self, at: CellKey) -> Option<&FileCached> {
        let node = self.node_at(at)?;
        if self.entered.contains(&node) {
            return None;
        }
        match self.results.of(node)? {
            FormulaResult::NotModeled { .. } => self.refused_file_caches.get(&node).map(|(cache, _)| cache),
            _ => None,
        }
    }

    /// The values the file held for an array formula that isn't calculated, for Save: as [`Self::cached_array`] while
    /// the file's values still show, or as [`Self::refused_file_cache`] once the calculation was refused.
    pub fn uncalculated_file_array(&self, anchor: CellKey) -> Option<Spill> {
        let node = self.node_at(anchor)?;
        if self.entered.contains(&node) {
            return None;
        }
        let array = match self.results.of(node)? {
            FormulaResult::FileCached(_) => self.cached_arrays.get(anchor),
            FormulaResult::NotModeled { .. } => self.refused_file_caches.get(&node)?.1.as_ref(),
            FormulaResult::Calculated { .. } => None,
        }?;
        array.moved_to(anchor)
    }

    /// The formulas whose value in the file no longer stands, for Save: an edit since the file was opened has changed
    /// something they read. Every other formula that can't be calculated waits for nothing (dc-pk2h0).
    pub fn changed_since_opening(&self, inputs: &ModelRoot) -> BTreeSet<CellKey> {
        let anchors = |state: &Self, nodes: &mut dyn Iterator<Item = NodeId>| {
            nodes.filter_map(|node| state.node(node).map(|record| record.anchor())).collect()
        };
        if self.early_edits.is_empty() {
            return anchors(self, &mut self.changed_inputs.iter().copied());
        }
        let bound = (self.bindings.len() < self.by_anchor.len()).then(|| crate::recalc::bound_copy(self, inputs));
        let state = bound.as_ref().unwrap_or(self);
        let mut roots = self.changed_inputs.clone();
        for area in &self.early_edits {
            state.index.dependents_of_area(inputs, *area, &mut roots);
        }
        anchors(state, &mut crate::recalc::edit_closure(state, inputs, roots).members().iter().copied())
    }

    /// Records the formulas an edit reaches that still show the file's values. What a formula reads is known once it
    /// is bound, by the first calculation: until then the cells an edit changes are kept (`areas`), or, where it
    /// changes more than cells (`None`), every formula counts as reached.
    pub(crate) fn inputs_changed(&mut self, reached: Vec<NodeId>, areas: Option<Vec<GridArea>>) {
        let unbound = self.bindings.len() < self.by_anchor.len();
        let every = unbound && areas.is_none();
        if unbound {
            for area in areas.into_iter().flatten() {
                if !self.early_edits.contains(&area) {
                    self.early_edits.push(area);
                }
            }
        }
        let every = every.then(|| self.by_anchor.values()).into_iter().flatten();
        let from_file: Vec<NodeId> = reached
            .iter()
            .chain(every)
            .filter(|node| {
                matches!(
                    self.results.of(**node),
                    Some(FormulaResult::FileCached(_) | FormulaResult::NotModeled { .. })
                )
            })
            .copied()
            .collect();
        self.changed_inputs.extend(from_file);
    }

    /// A local obligation, including Manual range demand retained for the next command.
    /// Transitive stale readers are additionally reported by `stale`.
    pub fn calculation_required_at(&self, at: CellKey) -> bool {
        self.node_at(at).is_some_and(|node| {
            let requirement = self.contract.requirement(node);
            self.pending.contains(&node)
                || self.range_redemand.contains(&node)
                || requirement.required != requirement.satisfied
        })
    }

    /// Return the identity of the current result view.
    pub fn result_view(&self) -> crate::contract::ReadViewId {
        crate::contract::ReadViewId(self.generation)
    }

    /// Return the identity of the attached workbook instance.
    pub fn workbook_instance(&self) -> crate::contract::WorkbookInstanceId {
        self.contract.workbook
    }

    /// Read requirement state for the formula at the specified cell.
    pub fn requirement_at(&self, at: CellKey) -> Option<crate::contract::RequirementState> {
        Some(self.contract.requirement(self.node_at(at)?))
    }

    /// Read the formula result together with its current validation outcome.
    pub fn validated_result(
        &self,
        inputs: &ModelRoot,
        at: CellKey,
    ) -> Option<crate::contract::FreshnessClaim> {
        let validation = self.validation(inputs);
        if validation.unsettled().contains(&self.node_at(at)?) {
            return None;
        }
        self.validated_with(inputs, &validation.progress, at)
    }

    /// Checks many results against this state, which cannot change meanwhile: what several of them read is
    /// looked through once (dc-flmmy).
    pub fn validation<'a>(&'a self, inputs: &'a ModelRoot) -> Validation<'a> {
        Validation {
            state: self,
            inputs,
            progress: crate::read::Progress::new(0),
            unsettled: Default::default(),
        }
    }

    fn validated_with(
        &self,
        inputs: &ModelRoot,
        progress: &crate::read::Progress,
        at: CellKey,
    ) -> Option<crate::contract::FreshnessClaim> {
        #[cfg(feature = "growth-counts")]
        crate::work_count::visit(1);
        let stamp = self.result(at)?.stamp()?;
        if stamp.reads.legacy_boundary
            || stamp.reads.external_cache
            || stamp.reads.uses_boundary_cache
            || stamp.reads.uses_imported_cache
        {
            return None;
        }
        let current = self.contract.requirement(stamp.node);
        (current.required == current.satisfied
            && crate::contract::certificate_valid(
                self,
                inputs,
                progress,
                stamp,
                self.contract.facts,
            ))
        .then(|| stamp.certification())
    }

    /// Every published spill, in anchor order.
    pub fn spills(&self) -> impl Iterator<Item = &Spill> {
        self.spills.iter()
    }

    /// The seed RAND, RANDBETWEEN and RANDARRAY draw from. Each recalculation mixes it with its
    /// tick and each formula's cell, so the draws differ from one recalculation to the next and
    /// a recalculation's draws can be reproduced from the seed and the tick.
    pub fn random_seed(&self) -> u64 {
        self.random_seed
    }

    /// The cells of `area` whose formula calls SUBTOTAL or AGGREGATE and those such a formula fills, which those
    /// functions leave out.
    pub fn subtotal_cells_in(&self, area: calc_value::GridArea) -> Vec<CellKey> {
        let filled = self.spills.meeting(area).into_iter().filter(|spill| self.subtotal_cells.contains(&spill.anchor()));
        let filled = filled.filter_map(|spill| area.intersection(spill.area())).flat_map(crate::data_table::cells_of);
        let own = self.subtotal_cells.range(area.first()..=area.last()).copied().filter(|at| area.contains(*at));
        own.chain(filled).collect()
    }

    /// The rows of `area` that hold something and that their sheet hides because it does not list them
    /// ([`calc_doc_model::AxisLayouts::rows_hidden_by_default`]), as the published results stand.
    pub fn rows_hidden_by_default(&self, inputs: &ModelRoot, area: GridArea) -> Vec<u32> {
        let layouts = inputs.definitions().axis_layouts();
        if !layouts.rows_hidden_by_default(area.sheet()) {
            return Vec::new();
        }
        let mut rows: BTreeSet<u32> =
            inputs.cells(area).into_iter().flatten().map(|(at, _)| at.row()).collect();
        for spill in self.spills.meeting(area) {
            let held = spill.area();
            rows.extend(
                held.first().row().max(area.first().row())..=held.last().row().min(area.last().row()),
            );
        }
        let within = area.first()..=area.last();
        rows.extend(self.by_anchor.range(within.clone()).map(|(at, _)| *at).filter(|at| area.contains(*at)).map(|at| at.row()));
        rows.extend(self.pivot_results.cells.range(within).map(|(at, _)| *at).filter(|at| area.contains(*at)).map(|at| at.row()));
        rows.retain(|row| !layouts.lists_row(area.sheet(), *row));
        rows.into_iter().collect()
    }

    /// Give an explicit worksheet-function call outside formula evaluation its own random
    /// stream. The call consumes no draws from a cell's retained evaluation.
    pub fn direct_function_random(&self) -> impl calc_fml::RandomSource + use<> {
        crate::random::RandomStream::for_direct_function(self.random_seed, self.allocate_tick())
    }

    /// Sets the seed RAND, RANDBETWEEN and RANDARRAY draw from (see
    /// [`EngineState::random_seed`]).
    pub fn set_random_seed(&mut self, seed: u64) {
        if self.random_seed != seed {
            self.random_seed = seed;
            self.volatile_input_version = self
                .volatile_input_version
                .checked_add(1)
                .expect("volatile input version exhausted");
            self.pending.extend(self.volatile.iter().copied());
            self.contract.invalidate(self.volatile.iter().copied());
            self.contract
                .facility_roots
                .extend(self.volatile.iter().copied());
        }
    }

    /// The environment every evaluation runs in (see [`EngineState::set_environment`]).
    pub fn environment(&self) -> Option<CalcEnvironment> {
        self.environment.map(|e| e.at(self.clock))
    }

    /// Sets the environment every evaluation runs in: the workbook's date system, the host's
    /// locale profile and clock. Date or locale changes invalidate every formula; clock changes
    /// invalidate volatile formulas and their dependents.
    /// The state of `inputs` built afresh ([`EngineState::new`]: every formula a node, every node
    /// pending, nothing published), keeping this state's tick counter, environment and random
    /// seed, so the next recalculation's tick follows this state's last. A host commits it for an
    /// edit that brings back a whole earlier revision ([`calc_doc_model::ModelRoot::restored`]).
    pub fn rebuilt(&self, inputs: &ModelRoot) -> EngineState {
        let mut state = EngineState::new(inputs);
        state.observe_result_differences = self.observe_result_differences;
        state.linked_workbooks = self.linked_workbooks.clone();
        state.linked_input_version = self.linked_input_version;
        let moved: Vec<u32> = self
            .linked_workbooks
            .keys()
            .copied()
            .filter(|number| self.link_targets.get(number) != state.link_targets.get(number))
            .collect();
        for number in moved {
            state.set_linked_workbook(number, None);
        }
        state.callables = self.callables.clone();
        state.last_tick = self.last_tick;
        state.tick_sequence = self.tick_sequence.clone();
        if crate::pivot::has_output(inputs.definitions().pivots()) {
            state.pivot_results = crate::pivot::calculate(
                inputs.definitions().pivots(),
                crate::CalcTick::new(state.allocate_tick()),
            );
        }
        state.view_sequence = self.view_sequence.clone();
        state.advance_view();
        state.environment = self.environment;
        state.clock = self.clock;
        state.volatile_input_version = self.volatile_input_version;
        state.workbook_facts = self.workbook_facts.clone();
        state.random_seed = self.random_seed;
        state.tables_deferred = self.tables_deferred;
        // The host sets these once, not before each calculation (dc-gxxk3).
        state.threads = self.threads;
        state.parallel_minimum = self.parallel_minimum;
        state.closure_edge_limit = self.closure_edge_limit;
        state.trace_nodes = self.trace_nodes;
        let nodes = state.by_anchor.values().copied().collect();
        state.contract.inherit_identity(&self.contract, nodes);
        state
    }

    /// [`EngineState::rebuilt`], keeping what the cells showed: each formula's published result
    /// stays on the node now at `moved(anchor)` (`None`: the cell is gone) as a stale display, with
    /// no stamp, so it proves nothing and the node stays pending (dc-1nbp.15). A host commits it
    /// for an undo of a structural edit and for a table rebuild, where Manual mode would otherwise
    /// show every formula cell empty until the next recalculation. A spill moves with its anchor, as
    /// under the edit itself, unless it then meets another.
    pub fn rebuilt_holding_results(
        &self,
        inputs: &ModelRoot,
        moved: &dyn Fn(CellKey) -> Option<CellKey>,
    ) -> EngineState {
        let mut state = self.rebuilt(inputs);
        let mut spills = Vec::new();
        for old in self.nodes() {
            let at = old.anchor();
            let Some(to) = moved(at) else {
                continue;
            };
            let Some(node) = state.node_at(to) else {
                continue;
            };
            if self.entered.contains(&old.id()) {
                // What it shows is still an older formula's value.
                state.entered.insert(node);
            }
            if let Some(result) = self.results.of(old.id()) {
                state
                    .results
                    .publish(node, to, result.clone().without_stamp(), None);
            }
            spills.extend(self.spills.get(at).and_then(|spill| spill.moved_to(to)));
            if let Some(spill) = self.cached_arrays.get(at).and_then(|spill| spill.moved_to(to))
                && state.cached_arrays.meeting(spill.area()).is_empty()
            {
                state.cached_arrays.insert(spill);
            }
        }
        state.crowded_spills = state.spills.insert_apart(spills);
        state
    }

    /// What the formula cells `deleted` names show, for the edit that deletes them to be undone
    /// ([`EngineState::hold_deleted`]).
    pub fn deleted_results(&self, deleted: &dyn Fn(CellKey) -> bool) -> DeletedResults {
        let mut held = DeletedResults::default();
        for node in self.nodes().filter(|node| deleted(node.anchor())) {
            self.keep_shown(node.anchor(), &mut held);
        }
        held
    }

    /// What the formula cells of `areas` show, for the edit that writes over them to be undone or redone.
    pub fn results_in(&self, areas: &[GridArea]) -> DeletedResults {
        let mut held = DeletedResults::default();
        let anchors: BTreeSet<CellKey> = areas.iter().flat_map(|area| self.anchors_in(*area)).collect();
        for at in anchors {
            self.keep_shown(at, &mut held);
        }
        held
    }

    fn keep_shown(&self, at: CellKey, held: &mut DeletedResults) {
        if let Some(result) = self.node_at(at).and_then(|node| self.results.of(node)) {
            held.results.push((at, result.clone().without_stamp()));
            held.spills.extend(self.spills.get(at).cloned());
            held.cached_arrays.extend(self.cached_arrays.get(at).cloned());
        }
    }

    /// Shows again what cells brought back by an undo showed when they were deleted: under Manual calculation
    /// nothing else fills them (dc-v3ikr.37). Like every held display it has no stamp, and the nodes stay pending.
    pub fn hold_deleted(&mut self, held: &DeletedResults) {
        for (at, result) in &held.results {
            if let Some(node) = self.node_at(*at) {
                self.show_held(node, *at, result.clone());
                // What a formula entered here since then filled goes with it.
                if let Some(spill) = self.spills.remove(*at) {
                    self.released_spills.insert(*at, spill);
                }
                self.cached_arrays.remove(*at);
            }
        }
        for (spills, index) in [
            (&held.spills, &mut self.spills),
            (&held.cached_arrays, &mut self.cached_arrays),
        ] {
            for spill in spills {
                if self.by_anchor.contains_key(&spill.anchor()) && index.meeting(spill.area()).is_empty() {
                    index.insert(spill.clone());
                }
            }
        }
        self.spills_changed();
    }

    /// Shows what `held` shows where `to` says its cells went, in the formula cells there that show nothing: cells cut or
    /// shifted under Manual calculation keep their values (dc-v3ikr.52). Whether there were any.
    pub fn hold_moved(&mut self, held: &DeletedResults, to: &dyn Fn(CellKey) -> Option<CellKey>) -> bool {
        let mut placed = BTreeSet::new();
        for (at, result) in &held.results {
            let Some(there) = to(*at) else { continue };
            let Some(node) = self.node_at(there) else { continue };
            if self.results.of(node).is_none() {
                if self.hold_result(there, result.clone()) {
                    placed.insert(*at);
                }
            } else if there == *at {
                // Its references followed the cells; it is no formula newly entered.
                self.entered.remove(&node);
            }
        }
        for spill in held.spills.iter().chain(&held.cached_arrays) {
            if placed.contains(&spill.anchor())
                && let Some(there) = to(spill.anchor())
                && let Some(moved) = spill.moved_to(there)
            {
                self.hold_spill(moved);
            }
        }
        !placed.is_empty()
    }

    /// Shows `result` in the formula cell `at` as a held display with no stamp: it proves nothing and
    /// the node stays pending. Under Manual calculation Excel places a copied or filled formula
    /// together with the value its source cell shows (dc-brv78). Returns whether the cell holds a formula.
    pub fn hold_result(&mut self, at: CellKey, result: FormulaResult) -> bool {
        let Some(node) = self.node_at(at) else {
            return false;
        };
        self.show_held(node, at, result.without_stamp());
        // The cells an array here filled are no part of the value shown now. Left, a circular reference would keep
        // them, and a save would find values beside a formula that fills one cell (dc-v3ikr.47).
        if let Some(spill) = self.spills.remove(at) {
            self.released_spills.insert(at, spill);
            self.spills_changed();
        }
        self.cached_arrays.remove(at);
        true
    }

    fn show_held(&mut self, node: NodeId, at: CellKey, result: FormulaResult) {
        self.results.publish(node, at, result, None);
        // A clean formula shows a value it did not calculate from here on, so it and its readers are due again.
        if self.pending.insert(node) {
            self.contract.invalidate([node]);
            // The readers are found when the next calculation begins, which then looks at every result.
            self.certificate_context = None;
        }
        // The shown value is a held cache like any other: a formula entered later reads it (dc-7fpkr).
        self.entered.remove(&node);
    }

    /// Spills were placed or taken away beside a calculation. Who reads a spill's cells reads its formula now: the
    /// readers kept from before no longer hold (dc-v3ikr.52), and the results of those readers are looked at again.
    fn spills_changed(&mut self) {
        self.spill_epoch += 1;
        self.certificate_context = None;
    }

    /// [`EngineState::hold_result`] with a value no calculation gave.
    pub fn hold_value(&mut self, at: CellKey, value: calc_value::CalcValue) -> bool {
        let tick = crate::CalcTick::new(self.last_tick);
        let calculation = crate::Calculation::new(self.revision(), tick, NumericMode::default());
        self.hold_result(at, FormulaResult::Calculated { value, calculation })
    }

    /// The formulas whose own number, or one they spill, `round` gives another value for its cell, each with what it
    /// then shows, for [`EngineState::hold_value`] and [`EngineState::hold_spill`].
    pub fn shown_rounded(&self, round: &dyn Fn(CellKey, f64) -> Option<f64>) -> Vec<(CellKey, calc_value::CalcValue, Option<Spill>)> {
        let shown = |at: CellKey, value: calc_value::CalcValue| match value.core_ref() {
            calc_value::CoreRef::Number(number) => match round(at, number) {
                Some(rounded) if rounded.to_bits() != number.to_bits() => (calc_value::CalcValue::number(rounded), true),
                _ => (value, false),
            },
            _ => (value, false),
        };
        let mut changed = Vec::new();
        for (at, result) in self.results() {
            let value = match result {
                FormulaResult::Calculated { value, .. } => value.clone(),
                FormulaResult::FileCached(cached) => cached.value().to_value(),
                FormulaResult::NotModeled { .. } => continue,
            };
            let (value, mut differs) = shown(at, value);
            let spill = self.spills.get(at).or_else(|| self.cached_arrays.get(at)).cloned().map(|spill| {
                let other = std::cell::Cell::new(false);
                let spill = spill.rounded(|at, value| {
                    let (value, differs) = shown(at, value);
                    other.set(other.get() | differs);
                    Ok::<_, std::convert::Infallible>(value)
                });
                differs |= other.get();
                spill.expect("no cell is refused")
            });
            if differs {
                changed.push((at, value, spill));
            }
        }
        changed
    }

    /// Shows `spill` around its anchor, as [`EngineState::hold_result`] shows the anchor's own value, unless it meets
    /// another.
    pub fn hold_spill(&mut self, spill: Spill) {
        let held = self.node_at(spill.anchor()).and_then(|node| self.results.of(node));
        let index = match held {
            Some(FormulaResult::FileCached(_)) => &mut self.cached_arrays,
            Some(_) => &mut self.spills,
            None => return,
        };
        if spill.is_fixed() {
            // An array over fixed cells takes them; a spill that reaches one of them shows its anchor alone.
            let reaching: Vec<CellKey> = index.meeting(spill.area()).iter().map(|spill| spill.anchor()).collect();
            for anchor in reaching {
                index.remove(anchor);
            }
        }
        if index.meeting(spill.area()).is_empty() {
            index.insert(spill);
        }
        self.spills_changed();
    }

    /// Rebase a package extension while retaining unchanged live holdings as stale displays.
    /// Every node remains pending; old read certificates are discarded. New worksheet caches
    /// enter through the ordinary imported-cache validator and never become calculated values.
    pub fn rebuilt_with_held_caches(
        &self,
        before: &ModelRoot,
        inputs: &ModelRoot,
        caches: impl IntoIterator<Item = (CellKey, FileCached)>,
    ) -> Result<Self, CacheWithoutFormula> {
        let imported = Self::with_file_caches(inputs, caches)?;
        let mut state = self.rebuilt(inputs);
        for (at, result) in imported.results() {
            if let Some(node) = state.node_at(at) {
                state.results.publish(node, at, result.clone(), None);
            }
        }
        for spill in imported.cached_arrays.iter() {
            if state.node_at(spill.anchor()).is_some() {
                state.cached_arrays.insert(spill.clone());
            }
        }
        for old in self.nodes() {
            let at = old.anchor();
            // A save/reload can materialise or resize a dynamic array's stored extent.
            // Identical formula input still owns its actual old spill as a stale holding;
            // saved dynamic extents do not turn that holding into a current calculation.
            // Fixed arrays and membership under another anchor retain the strict check.
            let dynamic_image_only = matches!(before.cell(at), Some(CellInput::Formula(_)))
                && [before.array_containing(at), inputs.array_containing(at)]
                    .into_iter()
                    .all(|array| {
                        array.is_none_or(|array| {
                            array.anchor() == at
                                && matches!(array.kind(), calc_doc_model::ArrayKind::Dynamic { .. })
                        })
                    });
            if before.cell(at) != inputs.cell(at)
                || before.array_containing(at) != inputs.array_containing(at) && !dynamic_image_only
            {
                continue;
            }
            let Some(node) = state.node_at(at) else {
                continue;
            };
            if self.entered.contains(&old.id()) {
                state.entered.insert(node);
            }
            if self.changed_inputs.contains(&old.id()) {
                state.changed_inputs.insert(node);
            }
            if let Some(result) = self.results.of(old.id()) {
                state
                    .results
                    .publish(node, at, result.clone().without_stamp(), None);
            }
            if let Some(spill) = self.spills.get(at) {
                state.spills.insert(spill.clone());
            }
            if let Some(spill) = self.cached_arrays.get(at) {
                state.cached_arrays.insert(spill.clone());
            }
            if let Some(area) = self.blocked_spills.get(&at) {
                state.blocked_spills.insert(at, *area);
            }
        }
        Ok(state)
    }

    /// Rebuild derived bindings/edges before a public ForceAll command. Authored
    /// identities, held caches and spills survive; existing result proofs do not.
    /// The owner must have no active calculation using this mutable graph.
    pub fn rebuild_bindings(&mut self) {
        // Excel's rebuild reorders the chain (q19-a3: I1 H1 H2 J1 K1 F1 E1 A1 ... for the saved I1 H2 H1 J1 K1
        // F1 B1 A1 ...) but the name stays J1 on dc_y2o (Q19 a3, a4). The rebuilt order is not derived; the
        // saved chain stands, which gives J1 there (dc-y2o.1).
        self.circular_reported = None;
        self.circular_before_entries = None;
        // Every binding is discarded together. Removing its edges individually
        // would repeatedly search and mutate indexes that are about to be empty.
        self.index.clear();
        for &node in self.by_anchor.values() {
            let Some(record) = self
                .nodes
                .get_mut(node.slot() as usize)
                .and_then(Option::as_mut)
                .filter(|record| record.id == node)
            else {
                continue;
            };
            record.prerequisites = None;
            record.dynamic = Vec::new();
            self.bindings.remove(&node);
        }
        self.volatile.clear();
        self.subtotal_cells.clear();
        self.templates.clear();
        self.plans = PlanCache::new();
        self.contract.bindings = self.contract.advance();
        self.mark_all_pending();
    }

    /// The links to other workbooks changed, or what the sheets `sheets` of them hold: the formulas that read those are
    /// calculated again.
    pub fn external_books_changed(&mut self, inputs: &ModelRoot, sheets: &std::collections::BTreeSet<SheetId>) {
        for (number, book) in inputs.definitions().external_books() {
            self.link_targets.insert(number, link_target(book));
        }
        let reads = |prerequisite: &crate::Prerequisite| match prerequisite {
            crate::Prerequisite::Cell(cell) => sheets.contains(&cell.sheet()),
            crate::Prerequisite::Area(area) => sheets.contains(&area.sheet()),
            crate::Prerequisite::AxisValue(interval) => sheets.contains(&interval.area().sheet()),
            crate::Prerequisite::SheetSpan(span) => sheets.contains(&span.target().sheet()),
            crate::Prerequisite::Name(_) => false,
        };
        let readers: Vec<NodeId> = self
            .nodes()
            .filter(|node| node.prerequisites().into_iter().flatten().chain(node.dynamic_prerequisites()).any(reads))
            .map(|node| node.id())
            .collect();
        if !readers.is_empty() {
            // What reads those in turn is looked at again as well.
            self.certificate_context = None;
        }
        self.contract.invalidate(readers.iter().copied());
        self.pending.extend(readers);
    }

    /// Sets the host's facts about the workbook's file, formats and views and the application
    /// that CELL and INFO read (dc-uar). Nothing is made pending: those functions are volatile,
    /// so every recalculation calculates them and reads the facts set last.
    pub fn set_workbook_facts(&mut self, facts: Option<Arc<dyn calc_fml::WorkbookFacts>>) {
        self.workbook_facts = facts;
        self.contract.facts = self.contract.advance();
    }

    /// Set the calculation's locale, workbook calendar and clock inputs.
    pub fn set_environment(&mut self, environment: Option<CalcEnvironment>) {
        let semantics = environment.map(Into::into);
        let clock = environment.and_then(|e| e.now);
        if self.environment != semantics {
            self.environment = semantics;
            self.contract.environment = self.contract.advance();
            self.contract.invalidate(self.by_anchor.values().copied());
            self.pending.extend(self.by_anchor.values().copied());
        } else if self.clock != clock {
            self.pending.extend(self.volatile.iter().copied());
            self.contract.invalidate(self.volatile.iter().copied());
            self.contract
                .facility_roots
                .extend(self.volatile.iter().copied());
        }
        if self.clock != clock {
            self.volatile_input_version = self
                .volatile_input_version
                .checked_add(1)
                .expect("clock epoch exhausted");
        }
        self.turn_day(clock);
        self.clock = clock;
    }

    /// Has formulas calculated from now on follow `environment`, and leaves the results there are as they stand: what
    /// Excel does when the workbook's date system changes.
    pub fn set_environment_from_now_on(&mut self, environment: CalcEnvironment) {
        let environment = Some(environment.into());
        if self.environment != environment {
            self.environment = environment;
            // A formula that is due again is calculated, also when what it reads is as it was.
            self.contract.day = self.contract.advance();
        }
    }

    /// Notes that the clock goes to another day, if it does.
    fn turn_day(&mut self, clock: Option<f64>) {
        if self.clock.map(f64::floor) != clock.map(f64::floor) {
            self.contract.day = self.contract.advance();
        }
    }

    /// Advances only the pass clock. Its readers are volatile; date and locale semantics stay
    /// unchanged, so unrelated formulas keep their calculated results.
    pub fn set_clock(&mut self, clock: Option<f64>) {
        if self.clock != clock {
            self.turn_day(clock);
            self.clock = clock;
            self.volatile_input_version = self
                .volatile_input_version
                .checked_add(1)
                .expect("clock epoch exhausted");
            self.pending.extend(self.volatile.iter().copied());
            self.contract.invalidate(self.volatile.iter().copied());
            self.contract
                .facility_roots
                .extend(self.volatile.iter().copied());
        }
    }

    /// Says that the filter of `sheet` is switched off by an edit that calculates at once; `None` when that is over.
    /// The calculation it starts still counts the rows hidden by hand as filtered, as if the filter were on (Excel
    /// 16.0.20729, engine cases cw-filterband-*, cw-filtervolatile-* and filterhide-range-after).
    pub fn filter_goes(&mut self, sheet: Option<SheetId>) {
        self.filter_left = sheet.map(|sheet| (sheet, false));
    }

    /// Says how far to the right `sheet` is used, formatted cells included, which the engine does not know, before a
    /// filter of it is set: the readers of cells further right are not calculated (Excel 16.0.20729, engine cases
    /// ms-filterextent-*). `None` when that is over.
    pub fn filter_reaches(&mut self, used: Option<(SheetId, u32)>) {
        self.filter_reach = used;
    }

    /// Makes the formulas pending that have no value because a cell they read had none.
    pub fn mark_valueless_pending(&mut self) {
        let valueless = |node: &NodeId| self.results.of(*node).is_none_or(FormulaResult::awaits_another_cell);
        let nodes: Vec<NodeId> = self.by_anchor.values().copied().filter(valueless).collect();
        self.contract.invalidate(nodes.iter().copied());
        self.pending.extend(nodes);
    }

    /// Makes the formulas in `areas` pending with all that read them, as Excel's `Range.Dirty` does: the next
    /// recalculation calculates them.
    pub fn mark_areas_pending(&mut self, inputs: &ModelRoot, areas: &[GridArea]) {
        let roots: BTreeSet<NodeId> = areas.iter()
            .flat_map(|area| self.by_anchor.range(area.first()..=area.last()).filter(|(at, _)| area.contains(**at)))
            .map(|(_, node)| *node)
            .collect();
        let dirty = crate::recalc::dirty_closure(self, inputs, roots.clone(), &|node| crate::recalc::invalidation_areas(self, inputs, node))
            .members()
            .to_vec();
        self.pending.extend(roots);
        self.contract.invalidate(dirty);
    }

    /// Makes every formula node pending, so that the next recalculation calculates every formula,
    /// as Excel's full calculation (`CalculateFull`, Ctrl+Alt+F9) does. Each node keeps its bound
    /// plan and its edges: nothing is compiled again and the graph is not rebuilt.
    pub fn mark_all_pending(&mut self) {
        self.contract.force_all = true;
        self.contract.invalidate(self.by_anchor.values().copied());
        // Built anew in node order, which builds the set in one pass (dc-dxm), rather than by
        // inserting every node.
        let mut nodes: Vec<NodeId> = self.pending.iter().copied().collect();
        nodes.extend(self.by_anchor.values().copied());
        nodes.sort_unstable();
        nodes.dedup();
        self.pending = nodes.into_iter().collect();
    }

    /// Replaces the dynamic prerequisites of a live node and files them in the graph. The index
    /// holds one edge for a cell or an area however many reasons the node has to read it, so an
    /// edge goes only when neither the placed references nor the new dynamic ones need it
    /// (dc-s9rw2): the index is always the union of the two lists.
    pub(crate) fn set_dynamic(&mut self, node: NodeId, dynamic: Vec<Prerequisite>) {
        if let Some(record) = self
            .nodes
            .get_mut(node.slot() as usize)
            .and_then(Option::as_mut)
            .filter(|record| record.id == node)
        {
            // Most evaluations read nothing beyond their placed references, so the edges are
            // unchanged and the index is left as it is (dc-10d9).
            if record.dynamic == dynamic {
                return;
            }
            let old = std::mem::replace(&mut record.dynamic, dynamic);
            let placed = record.prerequisites.as_deref().unwrap_or_default();
            self.index
                .remove(node, &no_longer_read(old, [placed, &record.dynamic]));
            self.index.insert(node, &record.dynamic);
        }
    }

    /// States what a live node reads, replacing what it read before, and files each prerequisite
    /// in the graph's reverse indexes. Its product caller is [`crate::begin_recalc`], which binds
    /// each unbound node's formula through CalcFml and states the cells, rectangles and whole
    /// rows or columns its references name; sheet spans have no product caller yet (dc-m3u's
    /// binding and calculation). Every sheet named must be in `inputs`, the snapshot at
    /// this state's revision.
    ///
    /// It is public because ceng-m1.1's acceptance cases state prerequisites with it by hand, the
    /// spans included. Stating prerequisites other than a bound node's placed references leaves
    /// the graph without edges its plan reads; ceng-m1.2's case does so on purpose to show that a
    /// read the graph did not order fails the recalculation
    /// ([`crate::RecalcFailure::UnscheduledRead`]) instead of reading an old value.
    pub fn set_prerequisites(
        &mut self,
        inputs: &ModelRoot,
        node: NodeId,
        prerequisites: Vec<Prerequisite>,
    ) -> Result<(), PrerequisiteError> {
        if inputs.revision() != self.revision {
            return Err(PrerequisiteError::StaleInputs {
                engine: self.revision,
                inputs: inputs.revision(),
            });
        }
        if self.node(node).is_none() {
            return Err(PrerequisiteError::UnknownNode(node));
        }
        if let Some(sheet) = prerequisites
            .iter()
            .flat_map(|prerequisite| prerequisite.sheets())
            .find(|sheet| inputs.sheet_by_id(*sheet).is_none())
        {
            return Err(PrerequisiteError::UnknownSheet(sheet));
        }
        if let Some(id) = prerequisites.iter().find_map(|p| match p {
            Prerequisite::Name(id) if inputs.definitions().name_table().get(*id).is_none() => {
                Some(*id)
            }
            _ => None,
        }) {
            return Err(PrerequisiteError::UnknownName(id));
        }
        let record = self.nodes[node.slot() as usize]
            .as_mut()
            .filter(|record| record.id == node)
            .ok_or(PrerequisiteError::UnknownNode(node))?;
        if let Some(old) = record.prerequisites.take() {
            self.index.remove(
                node,
                &no_longer_read(old, [&prerequisites, &record.dynamic]),
            );
        }
        self.index.insert(node, &prerequisites);
        record.prerequisites = Some(prerequisites);
        Ok(())
    }

    /// A non-cell graph participant from the canonical name table. Its body is evaluated
    /// in each use's context, so a name has no shared cell value or synthetic anchor.
    pub fn name_node<'a>(
        &self,
        inputs: &'a ModelRoot,
        id: NameId,
    ) -> Option<&'a calc_doc_model::NameNode> {
        (inputs.revision() == self.revision)
            .then(|| inputs.definitions().name_table().get(id))
            .flatten()
    }

    /// Formula users of this name, including aliases bound in their plans.
    pub fn name_dependents(&self, id: NameId) -> Vec<NodeId> {
        let mut out = BTreeSet::new();
        self.index.name_dependents(id, &mut out);
        out.into_iter().collect()
    }

    /// The formula cells that look `key` up, whether it is defined or not.
    pub fn name_lookups(&self, key: &calc_value::NameKey) -> Vec<CellKey> {
        let mut found = BTreeSet::new();
        self.index.namespace_dependents(key, &mut found);
        found.into_iter().filter_map(|node| Some(self.node(node)?.anchor())).collect()
    }

    /// Names bound from this name's body in live caller contexts.
    pub fn name_prerequisites(&self, id: NameId) -> Vec<NameId> {
        self.index.name_children(id)
    }

    /// Passive static analysis of already-bound names. Stale bindings and unbound callers
    /// return None; no name is compiled or evaluated for inspection.
    pub fn name_memo_candidates(
        &self,
        inputs: &ModelRoot,
        caller: NodeId,
    ) -> Option<Vec<calc_fml::NameMemoCandidate>> {
        if inputs.revision() != self.revision {
            return None;
        }
        let plan = self.instance(caller)?.plan();
        if !crate::contract::name_bindings_valid(inputs, plan.name_bindings())
            || !plan
                .callable_bindings()
                .iter()
                .all(|proof| self.callables.validates(proof))
        {
            return None;
        }
        Some(plan.name_memo_candidates())
    }

    /// Return statistics for the formula plan cache.
    pub fn plan_cache_stats(&self) -> calc_fml::PlanCacheStats {
        self.plans.stats()
    }

    /// [`Bindings::spills_reaching`].
    pub(crate) fn spills_reaching(&self, region: GridArea) -> Vec<(NodeId, &Binding)> {
        self.bindings
            .spills_reaching(region, |node| self.node(node).map(|record| record.anchor()))
    }

    /// The nodes anchored inside `area`, each once, in no particular order: for an area taller
    /// than it is wide, found column by column ([`AnchorIndex::in_columns`]), otherwise by ranging
    /// over the anchors in cell order between its corners.
    pub(crate) fn nodes_anchored_in(&self, area: GridArea) -> Vec<NodeId> {
        if area.row_count() > area.column_count() {
            self.anchor_index.in_columns(area).collect()
        } else {
            self.by_anchor
                .range(area.first()..=area.last())
                .filter(|(at, _)| area.contains(**at))
                .map(|(_, node)| *node)
                .collect()
        }
    }

    /// The anchors of the nodes inside `area`.
    pub fn anchors_in(&self, area: GridArea) -> impl Iterator<Item = CellKey> + '_ {
        self.by_anchor
            .range(area.first()..=area.last())
            .map(|(at, _)| *at)
            .filter(move |at| area.contains(*at))
    }

    /// The cells whose formulas read the cell `at` through a value edge (a placed reference or one
    /// their last evaluation computed), in cell order, each once: the anchors of the nodes the
    /// reverse index finds for it (dc-gf0, for a skin's dependency trace). A node not bound yet
    /// has no edges and is not among them.
    pub fn dependents_at(&self, inputs: &ModelRoot, at: CellKey) -> Vec<CellKey> {
        let mut nodes = BTreeSet::new();
        self.index.dependents_of_cell(inputs, at, &mut nodes);
        let mut cells: Vec<CellKey> = nodes
            .into_iter()
            .filter_map(|node| self.node(node).map(FormulaNode::anchor))
            .collect();
        cells.sort();
        cells.dedup();
        cells
    }

    /// Lazily yields anchors reading any part of the area. An anchor can occur for more than
    /// one edge. Bounded inspectors can stop at their budget without building a full list.
    pub fn readers_of_area<'a>(
        &'a self,
        inputs: &'a ModelRoot,
        area: GridArea,
    ) -> impl Iterator<Item = CellKey> + 'a {
        self.index
            .readers_of_area(inputs, area)
            .filter_map(|id| self.node(id).map(FormulaNode::anchor))
    }

    /// The nodes with a value edge covering `at`, without those in `leaving`, in ID order.
    pub(crate) fn dependents_of_cell(
        &self,
        inputs: &ModelRoot,
        at: CellKey,
        leaving: &BTreeSet<NodeId>,
    ) -> Vec<NodeId> {
        let mut out = BTreeSet::new();
        self.index.dependents_of_cell(inputs, at, &mut out);
        out.difference(leaving).copied().collect()
    }

    /// The live nodes that read a cell of `area`, those of `leaving` left out.
    pub(crate) fn dependents_of_area(
        &self,
        inputs: &ModelRoot,
        area: GridArea,
        leaving: &BTreeSet<NodeId>,
    ) -> Vec<NodeId> {
        let mut out = BTreeSet::new();
        self.index.dependents_of_area(inputs, area, &mut out);
        out.difference(leaving).copied().collect()
    }

    /// The nodes with a value edge covering one of `emptied`, the cells of `area` an edit empties,
    /// without those in `leaving`, in ID order. A node that reads only other cells of `area` is
    /// not among them.
    pub(crate) fn dependents_of_emptied(
        &self,
        inputs: &ModelRoot,
        area: GridArea,
        emptied: &[CellKey],
        leaving: &BTreeSet<NodeId>,
    ) -> Vec<NodeId> {
        let mut out = BTreeSet::new();
        self.index
            .dependents_of_cells_in_area(inputs, area, emptied, &mut out);
        out.difference(leaving).copied().collect()
    }

    pub(crate) fn set_revision(&mut self, revision: AuthoredRevision) {
        self.revision = revision;
    }

    /// Removes a live node: its edges, its plan, its anchor entry and its record, and releases its
    /// ID. Its published result stays until the next publication removes it.
    pub(crate) fn remove_node(&mut self, node: NodeId) {
        if let Some(record) = self
            .nodes
            .get_mut(node.slot() as usize)
            .and_then(|slot| slot.take_if(|record| record.id == node))
        {
            if let Some(prerequisites) = &record.prerequisites {
                self.index.remove(node, prerequisites);
            }
            self.index.remove(node, &record.dynamic);
            self.index.set_name_bindings(node, Vec::new());
            self.bindings.remove(&node);
            self.cached_arrays.remove(record.anchor);
            // Excel empties the cells beside the anchor at once, also under Manual calculation
            // (16.0.20625; dc-v3ikr.32).
            if let Some(spill) = self.spills.remove(record.anchor) {
                self.released_spills.insert(record.anchor, spill);
            }
            self.contract.retire(node);
            self.certificate_watch.remove(&node);
            self.certificate_candidates.remove(&node);
            self.volatile.remove(&node);
            self.entered.remove(&node);
            self.refused_file_caches.remove(&node);
            self.changed_inputs.remove(&node);
            self.table_waits.remove(node);
            self.subtotal_cells.remove(&record.anchor);
            self.pending.remove(&node);
            self.range_redemand.remove(&node);
            self.cycle_members.remove(&node);
            self.cycle_unmet.remove(&node);
            self.retired.insert(record.anchor);
            self.anchor_epoch = self
                .anchor_epoch
                .checked_add(1)
                .expect("anchor index version exhausted");
            self.results.retire(node, record.anchor);
            self.by_anchor.remove(&record.anchor);
            self.anchor_index.remove(record.anchor);
            let released = self.node_ids().release(node);
            debug_assert_eq!(
                released,
                Ok(()),
                "a live node's ID is live in its allocator"
            );
        }
    }

    /// Drops a live node's prerequisites and plan, leaving it unbound and pending.
    pub(crate) fn unbind_node(&mut self, node: NodeId) {
        self.drop_binding(node, true);
    }

    pub(crate) fn rebind_names(&mut self, node: NodeId) {
        self.drop_binding(node, false);
    }

    fn drop_binding(&mut self, node: NodeId, replace_formula: bool) {
        if let Some(record) = self
            .nodes
            .get_mut(node.slot() as usize)
            .and_then(Option::as_mut)
            .filter(|record| record.id == node)
        {
            if let Some(prerequisites) = record.prerequisites.take() {
                self.index.remove(node, &prerequisites);
            }
            let dynamic = std::mem::take(&mut record.dynamic);
            self.index.remove(node, &dynamic);
            self.bindings.remove(&node);
            self.volatile.remove(&node);
            self.subtotal_cells.remove(&record.anchor);
            self.pending.insert(node);
            if replace_formula {
                self.refused_file_caches.remove(&node);
                self.contract.replace(node);
            }
            self.index.set_name_bindings(node, Vec::new());
        }
    }

    /// Applies a structural edit's moves (L3, dc-m3u): each node whose anchor is `None` is
    /// removed with its result; every other node keeps its ID, moves to its new anchor with its
    /// published result, and is left unbound and pending, so the next recalculation binds its
    /// rewritten formula and calculates it. Published spills, templates and the record of
    /// removed results go: every formula is calculated again. Returns the removed nodes.
    pub(crate) fn apply_moves(&mut self, moves: Vec<(NodeId, Option<CellKey>)>) -> Vec<NodeId> {
        self.contract.coordinates = self.contract.advance();
        let mut removed = Vec::new();
        let mut held_spills = Vec::<Spill>::new();
        let mut cached_arrays = SpillIndex::default();
        let mut anchors = BTreeMap::new();
        let circular = self.circular_reported.and_then(|at| self.node_at(at));
        for (node, anchor) in moves {
            if self.node(node).is_none() {
                continue;
            }
            match anchor {
                None => {
                    self.remove_node(node);
                    removed.push(node);
                }
                Some(at) => {
                    // The node keeps its own result and its spill, which move with it and stay
                    // published until the next calculation, as in Excel under Manual calculation
                    // (engine cases manual-spills, state 14, dc-jxqs7, and fuzz-3fe00074b4015010,
                    // state 12, dc-v3ikr.17).
                    let was = self.node(node).map(|record| record.anchor());
                    if let Some(spill) = was.and_then(|was| self.spills.get(was)) {
                        held_spills.extend(spill.moved_to(at));
                    }
                    let cached = was.and_then(|was| self.cached_arrays.get(was));
                    if let Some(spill) = cached.and_then(|spill| spill.moved_to(at)) {
                        cached_arrays.insert(spill);
                    }
                    // The formula stays the same one, so a value of the file that a save keeps goes with it.
                    let from_file = self.refused_file_caches.remove(&node);
                    self.unbind_node(node);
                    self.refused_file_caches.extend(from_file.map(|cache| (node, cache)));
                    anchors.insert(node, at);
                }
            }
        }
        self.circular_reported = circular.and_then(|node| anchors.get(&node).copied());
        self.by_anchor.clear();
        for (node, at) in anchors {
            if let Some(record) = self
                .nodes
                .get_mut(node.slot() as usize)
                .and_then(Option::as_mut)
                .filter(|record| record.id == node)
            {
                record.anchor = at;
            }
            self.by_anchor.insert(at, node);
        }
        self.anchor_index = AnchorIndex::build(&self.by_anchor);
        self.bindings.anchors_moved();
        self.anchor_epoch = self
            .anchor_epoch
            .checked_add(1)
            .expect("anchor index version exhausted");
        // The results removed nodes left go with them.
        self.results.clear_orphans();
        self.retired.clear();
        self.released_spills.clear();
        self.spills = SpillIndex::default();
        self.crowded_spills = self.spills.insert_apart(held_spills);
        self.cached_arrays = cached_arrays;
        self.blocked_spills.clear();
        self.spill_epoch = self
            .spill_epoch
            .checked_add(1)
            .expect("occupancy version exhausted");
        self.templates.clear();
        self.subtotal_cells.clear();
        removed
    }

    /// Takes the spill last published at `anchor`, also where an edit has taken its formula away.
    pub(crate) fn take_spill(&mut self, anchor: CellKey) -> Option<Spill> {
        let released = self.released_spills.remove(&anchor);
        let held = self.spills.remove(anchor);
        if held.is_none() && released.is_some() {
            // The index has not had it since its release. One that comes back the same is no change to who reads the
            // values, but the readers kept from meanwhile no longer hold (dc-v3ikr.52).
            self.spill_epoch += 1;
        }
        held.or(released)
    }

    /// Records a node issued by this state's allocator at `anchor`, unbound. The caller makes it
    /// pending.
    pub(crate) fn add_node(&mut self, id: NodeId, anchor: CellKey) {
        self.anchor_epoch = self
            .anchor_epoch
            .checked_add(1)
            .expect("anchor index version exhausted");
        self.record_node(id, anchor);
        self.anchor_index.insert(anchor, id);
    }

    /// [`EngineState::add_node`] but for the anchor index, which [`EngineState::new`] builds once
    /// all its nodes are recorded.
    fn record_node(&mut self, id: NodeId, anchor: CellKey) {
        let slot = id.slot() as usize;
        if self.nodes.len() <= slot {
            self.nodes.resize_with(slot + 1, || None);
        }
        self.nodes[slot] = Some(FormulaNode {
            id,
            anchor,
            prerequisites: None,
            dynamic: Vec::new(),
        });
        self.by_anchor.insert(anchor, id);
        self.contract.replace(id);
    }
}

/// The prerequisites of `old` that none of the lists `still` holds: the edges to take out of the
/// index when `old` is replaced.
fn no_longer_read(mut old: Vec<Prerequisite>, still: [&[Prerequisite]; 2]) -> Vec<Prerequisite> {
    if old.len().saturating_mul(still[0].len() + still[1].len()) <= 1024 {
        old.retain(|edge| !still.iter().any(|list| list.contains(edge)));
    } else {
        let still: HashSet<Prerequisite> = still.into_iter().flatten().copied().collect();
        old.retain(|edge| !still.contains(edge));
    }
    old
}

/// Issues a node ID. [`IdAllocator::issue`] refuses only when every one of its `u32::MAX` slots is
/// live or retired: about four billion formulas held at once, or every slot issued about four
/// billion times. Like a collection's capacity overflow, that panics instead of returning a
/// refusal.
pub(crate) fn issue_node_id(ids: &mut IdAllocator<NodeId>) -> NodeId {
    ids.issue().expect("every node ID slot is live or retired")
}

#[cfg(test)]
mod binding_tests {
    use super::*;

    /// dc-gxxk3: a rebuilt state keeps every setting a host makes once.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_rebuilt_state_keeps_the_hosts_settings() {
        let root = ModelRoot::new(AuthoredRevision::new(0), vec![]).unwrap();
        let mut state = EngineState::new(&root);
        state.set_threads(3);
        state.set_parallel_minimum(7, 5);
        state.set_closure_edge_limit(11);
        state.set_node_tracing(true);
        state.set_tables_deferred(true);
        for rebuilt in [
            state.rebuilt(&root),
            state.rebuilt_holding_results(&root, &|at| Some(at)),
        ] {
            assert_eq!(rebuilt.threads, 3);
            assert_eq!(rebuilt.parallel_minimum, state.parallel_minimum);
            assert_eq!(rebuilt.closure_edge_limit, 11);
            assert!(rebuilt.trace_nodes && rebuilt.tables_deferred);
        }
    }

    /// dc-s9rw2: whatever order a node's placed and dynamic prerequisites are replaced in, the
    /// reverse index finds the readers a scan of both lists finds. The areas are equal, partly
    /// overlapping, nested and one cell wide, so one cell is read for several reasons at once.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_index_is_the_union_of_placed_and_dynamic_prerequisites() {
        use crate::graph::{AxisInterval, SheetSpan};
        use calc_doc_model::{Axis, CellInput, FormulaText, SheetEntry, SheetKey, SheetName};
        use calc_value::{ExcelText, GridArea};
        let excel = ExcelText::from_interop_assignment;
        let mut ids = IdAllocator::<SheetId>::new();
        let sheets: Vec<SheetId> = (0..2).map(|_| ids.issue().unwrap()).collect();
        let s = sheets[0];
        let entries = sheets.iter().zip(1u32..).map(|(id, key)| {
            let name = SheetName::new(excel(&format!("Sheet{key}"))).unwrap();
            let visible = calc_doc_model::SheetVisibility::Visible;
            SheetEntry::new(*id, SheetKey::new(key), name, visible)
        });
        let at = |row, column| CellKey::new(s, row, column).unwrap();
        let formula = CellInput::Formula(FormulaText::new(excel("1")).unwrap());
        let root = ModelRoot::with_definitions(
            AuthoredRevision::new(0),
            entries.collect(),
            vec![(at(9, 9), formula.clone()), (at(9, 10), formula)],
            Default::default(),
            calc_doc_model::Definitions::new(vec![], vec![], vec![], []),
        )
        .unwrap();
        let area =
            |top, left, bottom, right| GridArea::new(at(top, left), at(bottom, right)).unwrap();
        let choices = [
            Prerequisite::Cell(at(2, 1)),
            Prerequisite::Area(area(2, 1, 2, 1)),
            Prerequisite::Area(area(2, 1, 3, 1)),
            Prerequisite::Area(area(1, 1, 3, 2)),
            Prerequisite::Area(area(3, 1, 5, 3)),
            Prerequisite::Cell(at(3, 3)),
            Prerequisite::AxisValue(AxisInterval::new(s, Axis::Rows, 2, 3).unwrap()),
            Prerequisite::AxisValue(AxisInterval::new(s, Axis::Columns, 1, 2).unwrap()),
            Prerequisite::SheetSpan(SheetSpan::new(area(2, 1, 3, 1), sheets[1])),
        ];
        let mut state = EngineState::new(&root);
        let nodes: Vec<NodeId> = state.nodes().map(FormulaNode::id).collect();
        assert_eq!(nodes.len(), 2);
        let mut draw = 0x2545_f491_4f6c_dd1du64;
        for step in 0..600 {
            draw ^= draw << 13;
            draw ^= draw >> 7;
            draw ^= draw << 17;
            let node = nodes[(draw & 1) as usize];
            let list: Vec<Prerequisite> = choices
                .iter()
                .enumerate()
                .filter(|(bit, _)| (draw >> (8 + 2 * bit)) & 3 == 0)
                .map(|(_, edge)| *edge)
                .collect();
            match (draw >> 1) & 7 {
                0 => state.unbind_node(node),
                1..=3 => state.set_prerequisites(&root, node, list).unwrap(),
                _ => state.set_dynamic(node, list),
            }
            for row in 1..=6 {
                for column in 1..=4 {
                    let cell = at(row, column);
                    let mut scanned: Vec<CellKey> = state
                        .nodes()
                        .filter(|node| {
                            let placed = node.prerequisites().unwrap_or_default();
                            let mut reads = placed.iter().chain(node.dynamic_prerequisites());
                            reads.any(|edge| edge.covers(cell))
                        })
                        .map(FormulaNode::anchor)
                        .collect();
                    scanned.sort();
                    assert_eq!(
                        state.dependents_at(&root, cell),
                        scanned,
                        "step {step} {cell:?}"
                    );
                }
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn spill_members_follow_replacement_clone_and_node_slot_reuse() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let anchor = calc_fml::reference::FormulaAnchor::new(CellKey::new(sheet, 1, 1).unwrap());
        let root = ModelRoot::new(AuthoredRevision::new(0), vec![]).unwrap();
        let plan = calc_fml::compile(
            &calc_fml::parse_formula("=1"),
            calc_fml::reference::ReferenceNotation::A1,
            anchor,
            &crate::read::SnapshotCatalog::new(&root),
            &mut PlanCache::new(),
        )
        .unwrap();
        let placed = |role| Binding::Placed(calc_fml::instantiate(&plan, anchor), role);
        let members = |bindings: &Bindings| {
            let indexed: Vec<_> = bindings.spill_iter().map(|(node, _)| *node).collect();
            let scanned: Vec<_> = bindings
                .iter()
                .filter(|(_, binding)| matches!(binding, Binding::Placed(_, ArrayRole::Spill)))
                .map(|(node, _)| *node)
                .collect();
            assert_eq!(indexed, scanned);
            indexed
        };
        let mut ids = IdAllocator::<NodeId>::new();
        let first = ids.issue().unwrap();
        let second = ids.issue().unwrap();
        let mut bindings = Bindings::default();
        bindings.insert(second, placed(ArrayRole::Spill));
        bindings.insert(first, placed(ArrayRole::Spill));
        assert_eq!(members(&bindings), vec![first, second]);
        let pinned = bindings.clone();
        bindings.insert(first, placed(ArrayRole::Cell));
        assert_eq!(members(&bindings), vec![second]);
        bindings.insert(first, placed(ArrayRole::Spill));
        bindings.insert(first, Binding::Refused(NotModeled::FormulaText));
        assert_eq!(members(&bindings), vec![second]);
        bindings.remove(&first);
        ids.release(first).unwrap();
        let reused = ids.issue().unwrap();
        assert_eq!(reused.slot(), first.slot());
        assert_ne!(reused, first);
        bindings.insert(reused, placed(ArrayRole::Spill));
        bindings.remove(&first);
        assert_eq!(members(&bindings), vec![reused, second]);
        assert_eq!(members(&pinned), vec![first, second]);
        bindings.remove(&reused);
        bindings.remove(&second);
        assert!(members(&bindings).is_empty());
    }
}

//! Which what-if tables a recalculation leaves as they are although something they follow from changed.
//!
//! Excel calculates a volatile formula and all that follows from it every time, and a change does not travel through
//! those cells: they are calculated anyway. The cells of a what-if table are no such cells when it is the table's
//! input cell alone that is volatile, for the table puts its own values there. So a change that reaches the table's
//! formula only through cells that calculate every time never reaches the table, which keeps its values, `#REF!`
//! included, until something else asks for it: its formulas or its row or column values are entered, a cell that is
//! not calculated every time brings a change to them, or everything is calculated (Excel 16.0.20729, engine cases
//! other-trialform-*, trialstale-* and trialdue-*).
//!
//! The other rule is for a table that follows from another one. A change that reaches it only through the other
//! table's cells is not seen before these are calculated, so the calculation that renews them leaves it as it is, and
//! the next one, whatever it is for, calculates it, and then with everything that changed since (engine cases
//! cw-triallink-*).
//!
//! A table whose formula follows from the table's own cells is no circular reference. Excel calculates its cells once,
//! row by row, each with what the others hold then, and the formula after them ([`reads_itself`]).

use std::collections::{BTreeMap, BTreeSet};

use calc_doc_model::{DataTable, DataTableInputs, ModelRoot};
use calc_value::{CellKey, GridArea, NodeId};

use crate::recalc::{dirty_closure, invalidation_areas, published_areas, reached};
use crate::state::EngineState;

/// The state of that rule between two calculations. All sets hold nodes, which stay when cells move.
#[derive(Clone, Debug, Default)]
pub(crate) struct TableWaits {
    /// The table cells that keep their values.
    kept: BTreeSet<NodeId>,
    /// Counts the changes to `kept`.
    epoch: u64,
    /// The table cells that a change reached and that have not been calculated since.
    due: BTreeSet<NodeId>,
    /// As of the last calculation: the cells of the tables that their volatile input cells alone reach.
    watched: BTreeSet<NodeId>,
    /// As of the last calculation: the tables' formulas, and row and column values, that are calculated every time.
    always: BTreeSet<NodeId>,
    /// The cells of the tables that an edit since the last calculation reached only through another table.
    behind: BTreeSet<NodeId>,
    /// The cells of the tables that such an edit reached past the other tables: these don't wait, whatever else changes.
    direct: BTreeSet<NodeId>,
    /// The cells of the tables that came with the file and that no edit has reached since; `None` before the first edit.
    fresh: Option<BTreeSet<NodeId>>,
    /// Those of them that the last calculation left for the next one.
    left: BTreeSet<NodeId>,
}

impl TableWaits {
    /// Whether any table keeps its values.
    pub(crate) fn any(&self) -> bool {
        !self.kept.is_empty()
    }

    /// Whether the next calculation has to look which tables keep their values.
    pub(crate) fn in_question(&self) -> bool {
        !self.kept.is_empty() || !self.watched.is_empty() || !self.behind.is_empty() || !self.direct.is_empty()
    }

    pub(crate) fn keeps(&self, node: NodeId) -> bool {
        self.any() && self.kept.contains(&node)
    }

    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    fn keep(&mut self, kept: BTreeSet<NodeId>) {
        self.epoch += u64::from(self.kept != kept);
        self.kept = kept;
    }


    /// The nodes for which `published` is true have been calculated.
    pub(crate) fn calculated(&mut self, published: impl Fn(NodeId) -> bool) {
        self.due.retain(|node| !published(*node));
    }

    /// `node` is gone.
    pub(crate) fn remove(&mut self, node: NodeId) {
        self.epoch += u64::from(self.kept.remove(&node));
        self.due.remove(&node);
        self.watched.remove(&node);
        self.always.remove(&node);
        self.behind.remove(&node);
        self.direct.remove(&node);
        if let Some(fresh) = &mut self.fresh {
            fresh.remove(&node);
        }
        self.left.remove(&node);
    }

    /// An edit reached table cells through another table, or past it.
    pub(crate) fn wait_behind(&mut self, reached: Reached) {
        if let Some(nodes) = reached.fresh {
            self.fresh = Some(nodes.into_iter().collect());
        }
        if let Some(fresh) = &mut self.fresh {
            for node in reached.direct.iter().chain(&reached.behind) {
                fresh.remove(node);
            }
        }
        self.direct.extend(reached.direct);
        self.behind.extend(reached.behind);
        self.behind.retain(|node| !self.direct.contains(node));
    }
}

/// The table cells that an edit reaches ([`behind_another`]).
#[derive(Debug, Default)]
pub(crate) struct Reached {
    /// Only through another table.
    behind: Vec<NodeId>,
    /// Also without one.
    direct: Vec<NodeId>,
    /// Before the first edit of a file: the cells of all its tables.
    fresh: Option<Vec<NodeId>>,
}

/// The cells of all tables, when no edit came before.
pub(crate) fn fresh(state: &EngineState, inputs: &ModelRoot) -> Option<Vec<NodeId>> {
    let tables = inputs.definitions().data_tables().iter();
    state.table_waits.fresh.is_none().then(|| tables.flat_map(|table| cells(state, inputs, table)).collect())
}

impl Reached {
    pub(crate) fn with_fresh(self, fresh: Option<Vec<NodeId>>) -> Self {
        Self { fresh, ..self }
    }
}

/// The table cells `nodes` are calculated by the next calculation. Those that kept their values wait for it from now on.
pub(crate) fn touch(state: &mut EngineState, nodes: Vec<NodeId>) {
    let waits = &mut state.table_waits;
    let released: Vec<NodeId> = nodes.iter().copied().filter(|node| waits.kept.remove(node)).collect();
    waits.due.extend(nodes);
    waits.epoch += u64::from(!released.is_empty());
    state.contract.invalidate(released.iter().copied());
    state.pending.extend(released);
}

/// The cells `table` reads as they are: its formulas and its row and column values.
fn sources(table: &DataTable) -> [Option<GridArea>; 2] {
    let area = table.area();
    let (sheet, first, last) = (area.sheet(), area.first(), area.last());
    let part = |rows: (u32, u32), columns: (u32, u32)| {
        GridArea::new(CellKey::new(sheet, rows.0, columns.0).ok()?, CellKey::new(sheet, rows.1, columns.1).ok()?).ok()
    };
    // A table with two input cells has its formula in the corner.
    let corner = u32::from(matches!(table.inputs(), DataTableInputs::Both { .. }));
    let (above, beside) = (first.row() - 1, first.column() - 1);
    [
        part((above, above), (first.column() - corner, last.column())),
        part((first.row(), last.row()), (beside, beside)),
    ]
}

/// The formulas of `table`: a change of one calculates the whole table.
pub(crate) fn formulas(table: &DataTable) -> Option<GridArea> {
    let [above, beside] = sources(table);
    match table.inputs() {
        DataTableInputs::Column(_) => above,
        DataTableInputs::Row(_) => beside,
        DataTableInputs::Both { .. } => above.map(|above| GridArea::cell(above.first())),
    }
}

fn input_cells(table: &DataTable) -> Vec<CellKey> {
    match table.inputs() {
        DataTableInputs::Row(cell) | DataTableInputs::Column(cell) => vec![cell],
        DataTableInputs::Both { row, column } => vec![row, column],
    }
}

/// The formulas whose values stand in `area`, also those of arrays that fill cells of it.
pub(crate) fn formulas_in(state: &EngineState, area: GridArea) -> impl Iterator<Item = NodeId> + '_ {
    let filled = state.spills.meeting(area).into_iter().filter_map(|spill| state.node_at(spill.anchor()));
    state.nodes_anchored_in(area).into_iter().chain(filled.collect::<Vec<_>>())
}

fn source_formulas(state: &EngineState, table: &DataTable) -> Vec<NodeId> {
    sources(table).into_iter().flatten().flat_map(|area| formulas_in(state, area)).collect()
}

/// The table cells among the nodes of `table`.
fn cells(state: &EngineState, inputs: &ModelRoot, table: &DataTable) -> Vec<NodeId> {
    let mut nodes = state.nodes_anchored_in(table.area());
    nodes.retain(|node| state.node(*node).is_some_and(|node| crate::data_table::is_table_cell(inputs, node.anchor())));
    nodes
}

/// The cells of the tables whose formulas, or row or column values, an edit of the cells `areas` enters. One of them is
/// enough for the whole table.
pub(crate) fn touched(state: &EngineState, inputs: &ModelRoot, areas: &[GridArea]) -> Vec<NodeId> {
    let tables = inputs.definitions().data_tables().iter();
    let entered = |table: &&DataTable| {
        let mut parts = sources(table).into_iter().flatten();
        parts.any(|part| areas.iter().any(|area| area.intersection(part).is_some()))
    };
    tables.filter(entered).flat_map(|table| cells(state, inputs, table)).collect()
}

/// The cells of the tables that an edit of the cells `areas` reaches, apart from those it reaches through the table's own
/// input cells: those it reaches only through another table's cells, and the others. `roots` are the formulas that the
/// edit concerns, and `members` they and all that follow from them.
///
/// The first edit that reaches a table of the file counts as one past the other tables also when it is of the table's
/// input cell. Later ones don't, so the table is then left behind every other time (engine cases cw-triallink-linked-*).
pub(crate) fn behind_another(
    state: &EngineState,
    inputs: &ModelRoot,
    areas: &[GridArea],
    roots: &BTreeSet<NodeId>,
    members: &[NodeId],
) -> Reached {
    let tables = inputs.definitions().data_tables();
    if tables.iter().nth(1).is_none() {
        return Reached::default();
    }
    let in_table = |node: NodeId| {
        state.node(node).is_some_and(|record| crate::data_table::is_table_cell(inputs, record.anchor()))
    };
    let concerned: BTreeSet<NodeId> = members.iter().copied().filter(|node| in_table(*node)).collect();
    let concerned: Vec<(&DataTable, Vec<NodeId>)> = tables
        .iter()
        .map(|table| (table, cells(state, inputs, table)))
        .filter(|(_, cells)| cells.iter().any(|cell| concerned.contains(cell)))
        .collect();
    let mut found = Reached::default();
    for (table, cells) in concerned {
        let at_input = |area: &GridArea| {
            input_cells(table).iter().any(|cell| *area == GridArea::cell(*cell) && state.node_at(*cell).is_none())
        };
        let tried = areas.iter().any(at_input);
        let untouched = state.table_waits.fresh.as_ref().is_none_or(|fresh| cells.iter().all(|cell| fresh.contains(cell)));
        if tried && untouched {
            found.direct.extend(cells);
            continue;
        }
        // The table puts its own values into its input cells.
        let roots: BTreeSet<NodeId> = match tried {
            false => roots.clone(),
            true => {
                let mut others = BTreeSet::new();
                for area in areas.iter().filter(|area| !at_input(area)) {
                    state.index.dependents_of_area(inputs, *area, &mut others);
                    others.extend(formulas_in(state, *area));
                }
                others
            }
        };
        let sources = source_formulas(state, table);
        let others: BTreeSet<NodeId> =
            members.iter().copied().filter(|node| in_table(*node) && !cells.contains(node)).collect();
        let reaches = |roots: &BTreeSet<NodeId>, passes: &dyn Fn(NodeId) -> bool| {
            let passes = |node: NodeId, _: NodeId| passes(node);
            let found = reached(state, inputs, roots, &|node| invalidation_areas(state, inputs, node), Some(&passes));
            found.members().iter().any(|node| sources.contains(node))
        };
        if reaches(&roots, &|node| !in_table(node)) {
            found.direct.extend(cells);
        } else if reaches(&others, &|node| !cells.contains(&node)) {
            found.behind.extend(cells);
        }
    }
    found
}

/// Whether the formulas of `table` follow from its own cells: `=A1+D2` above D2 and D3, which put 3 and 4 into A1.
/// Every calculation that reaches them then goes on from what the last one gave (engine cases ms-trialself-*).
pub(crate) fn reads_itself(state: &EngineState, inputs: &ModelRoot, table: &DataTable) -> bool {
    /// A larger table stays a circular reference.
    const FEW: u64 = 1024;
    if table.area().cell_count() > FEW {
        return false;
    }
    let sources = source_formulas(state, table);
    if sources.is_empty() {
        return false;
    }
    let own: BTreeSet<NodeId> = cells(state, inputs, table).into_iter().collect();
    let passes = |_: NodeId, reader: NodeId| !own.contains(&reader);
    let found = reached(state, inputs, &own, &|node| published_areas(state, inputs, node), Some(&passes));
    found.members().iter().any(|node| sources.contains(node))
}

/// Those of the table cells `nodes` whose table reads itself.
pub(crate) fn of_own_readers(state: &EngineState, inputs: &ModelRoot, nodes: &[NodeId]) -> Vec<NodeId> {
    let mut tables: BTreeMap<CellKey, bool> = BTreeMap::new();
    let mut of_own = |node: &NodeId| {
        let table = state.node(*node).and_then(|node| inputs.definitions().data_table_containing(node.anchor()));
        table.is_some_and(|table| *tables.entry(table.area().first()).or_insert_with(|| reads_itself(state, inputs, table)))
    };
    nodes.iter().copied().filter(|node| of_own(node)).collect()
}

/// The edges to leave out of an order in which each table that reads itself comes before its formulas: from each of
/// its formulas to its cells.
pub(crate) fn own_edges(state: &EngineState, inputs: &ModelRoot) -> BTreeMap<NodeId, BTreeSet<NodeId>> {
    let mut edges: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
    for table in inputs.definitions().data_tables().iter().filter(|table| reads_itself(state, inputs, table)) {
        let own = cells(state, inputs, table);
        for source in source_formulas(state, table) {
            edges.entry(source).or_default().extend(own.iter().copied());
        }
    }
    edges
}

/// Before a calculation, which `renewed` says calculates everything: finds the tables that keep their values. `changed`
/// are the formulas that waited before what every calculation calculates was added.
///
/// The entry of a formula, `entry`, calculates little else and leaves a table behind another where it is.
pub(crate) fn settle(
    state: &mut EngineState,
    inputs: &ModelRoot,
    changed: &BTreeSet<NodeId>,
    renewed: bool,
    entry: bool,
) {
    if entry {
        settle_volatile(state, inputs, changed, renewed);
        let left = state.table_waits.left.clone();
        keep_also(state, left);
        return;
    }
    let left: Vec<NodeId> = std::mem::take(&mut state.table_waits.left).into_iter().collect();
    touch(state, left);
    settle_volatile(state, inputs, changed, renewed);
    let behind = std::mem::take(&mut state.table_waits.behind);
    state.table_waits.direct.clear();
    if !renewed {
        let has_value = |node: &NodeId| state.results.of(*node).is_some_and(|result| result.calculated().is_some());
        let behind: BTreeSet<NodeId> =
            behind.into_iter().filter(|node| !state.table_waits.due.contains(node) && has_value(node)).collect();
        state.table_waits.left.clone_from(&behind);
        keep_also(state, behind);
    }
}

fn keep_also(state: &mut EngineState, mut nodes: BTreeSet<NodeId>) {
    if !nodes.is_empty() {
        nodes.extend(state.table_waits.kept.iter().copied());
        state.table_waits.keep(nodes);
    }
}

/// The first rule of this module.
fn settle_volatile(state: &mut EngineState, inputs: &ModelRoot, changed: &BTreeSet<NodeId>, renewed: bool) {
    let waits = &state.table_waits;
    let mut kept: BTreeSet<NodeId> = BTreeSet::new();
    let mut tables: BTreeMap<CellKey, (DataTable, Vec<NodeId>)> = BTreeMap::new();
    for node in waits.kept.union(&waits.watched).copied().filter(|node| !renewed && !waits.due.contains(node)) {
        // A new cell of a table, or one that moved, has to be calculated.
        let calculated = state.bindings.contains_key(&node)
            && state.results.of(node).is_some_and(|result| result.calculated().is_some());
        let table = state.node(node).and_then(|record| inputs.definitions().data_table_containing(record.anchor()));
        if let Some(table) = table.filter(|_| calculated) {
            kept.insert(node);
            tables.entry(table.area().first()).or_insert_with(|| (*table, Vec::new())).1.push(node);
        }
    }
    state.table_waits.keep(kept.clone());
    while !tables.is_empty() {
        // A table that the last round released passes on what reaches it.
        let released = state.table_waits.due.iter();
        let roots: BTreeSet<NodeId> = changed
            .iter()
            .chain(released)
            .copied()
            .filter(|node| !kept.contains(node) && state.node(*node).is_some())
            .collect();
        // What an array that calculates every time may fill beyond what it fills now is no change.
        let reached = dirty_closure(state, inputs, roots, &|node| match state.volatile.contains(&node) {
            true => published_areas(state, inputs, node),
            false => invalidation_areas(state, inputs, node),
        });
        let reached: BTreeSet<NodeId> = reached.members().iter().copied().collect();
        let always = &state.table_waits.always;
        let mut due = Vec::new();
        tables.retain(|_, (table, nodes)| {
            let stays = !source_formulas(state, table).iter().any(|node| reached.contains(node) && !always.contains(node));
            if !stays {
                due.append(nodes);
            }
            stays
        });
        if due.is_empty() {
            break;
        }
        // Another table may follow from these.
        for node in &due {
            kept.remove(node);
        }
        touch(state, due);
    }
}

/// After a calculation: finds the tables that their volatile input cells alone reach, for the next one.
pub(crate) fn watch(state: &mut EngineState, inputs: &ModelRoot) {
    let tables = inputs.definitions().data_tables();
    let volatile: BTreeSet<NodeId> = state.volatile.iter().copied().filter(|node| state.node(*node).is_some()).collect();
    state.table_waits.always.clear();
    state.table_waits.watched.clear();
    if tables.is_empty() || volatile.is_empty() {
        return;
    }
    struct Table {
        sources: Vec<NodeId>,
        cells: Vec<NodeId>,
        inputs: Vec<CellKey>,
    }
    let mut left: Vec<Table> = tables
        .iter()
        .map(|table| Table {
            sources: source_formulas(state, table),
            cells: cells(state, inputs, table),
            inputs: input_cells(table),
        })
        .collect();
    let areas = |state: &EngineState, node| published_areas(state, inputs, node);
    let (before, epoch) = (state.table_waits.kept.clone(), state.table_waits.epoch);
    let mut roots = volatile;
    let mut always;
    loop {
        // The other tables pass nothing on.
        state.table_waits.keep(left.iter().flat_map(|table| table.cells.iter().copied()).collect());
        let found = dirty_closure(state, inputs, roots.clone(), &|node| areas(state, node));
        always = found.members().iter().copied().collect::<BTreeSet<_>>();
        // A table calculates every time when something volatile reaches it past its own input cells.
        let mut past: BTreeMap<Vec<CellKey>, BTreeSet<NodeId>> = BTreeMap::new();
        let (every_time, others): (Vec<Table>, Vec<Table>) = left.into_iter().partition(|table| {
            if !table.sources.iter().any(|node| always.contains(node)) {
                return false;
            }
            let reached = past.entry(table.inputs.clone()).or_insert_with(|| {
                let at_input: BTreeSet<NodeId> =
                    table.inputs.iter().flat_map(|cell| formulas_in(state, GridArea::cell(*cell))).collect();
                let roots = roots.difference(&at_input).copied().collect();
                let passes = |node: NodeId, _: NodeId| !at_input.contains(&node);
                let found = reached(state, inputs, &roots, &|node| areas(state, node), Some(&passes));
                found.members().iter().copied().collect()
            });
            table.sources.iter().any(|node| reached.contains(node))
        });
        left = others;
        if every_time.is_empty() {
            break;
        }
        roots.extend(every_time.iter().flat_map(|table| table.cells.iter().copied()));
    }
    let kept: BTreeSet<NodeId> = before.iter().copied().filter(|node| !roots.contains(node)).collect();
    let unchanged = kept == before;
    state.table_waits.keep(kept);
    if unchanged {
        state.table_waits.epoch = epoch;
    }
    let is_always = |node: &NodeId| always.contains(node);
    let watched = left.iter().filter(|table| table.sources.iter().any(is_always));
    state.table_waits.watched = watched.flat_map(|table| table.cells.iter().copied()).collect();
    let sources = tables.iter().flat_map(|table| source_formulas(state, table));
    state.table_waits.always = sources.filter(is_always).collect();
}

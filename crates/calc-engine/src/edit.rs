//! Preparing and committing the engine's share of an authored edit (plan 3.3): `prepare_edit`
//! reads the state and the base snapshot, stages the edit's effects on the graph and reserves the
//! IDs of the nodes it adds, changing no node or edge; `commit_edit` applies the prepared change
//! and returns no error.

use crate::graph::Prerequisite;
use crate::state::{Binding, EngineState, issue_node_id};
use calc_doc_model::{DataTable, 
    AuthoredRevision, Axis, CellInput, ModelRoot, OpBatch, SheetEdit, WorkbookOp, moved_area, moved_cell,
};
use calc_value::{CellKey, GridArea, NameKey, NodeId, SheetId};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

/// A change to the graph's formula nodes that an edit stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeChange {
    /// A formula enters a cell that held none. Its ID is reserved when the change is prepared.
    Added {
        /// New formula node.
        node: NodeId,
        /// Cell receiving the node.
        at: CellKey,
    },
    /// The cell's formula is set again, to the same text or another. The node keeps its ID and
    /// loses its prerequisites until the new formula's plan is bound.
    Replaced {
        /// Replacement formula node.
        node: NodeId,
        /// Cell whose formula was replaced.
        at: CellKey,
    },
    /// The cell no longer holds a formula. The node, its edges and its ID go when the change
    /// commits.
    Removed {
        /// Retired formula node.
        node: NodeId,
        /// Cell from which the node was removed.
        at: CellKey,
    },
}

/// An authored input the edit changes, with its direct graph users in ID order, without
/// the nodes the same edit replaces or removes. Names include scoped missing-name watches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputSeed<'r> {
    /// A scoped definition edit and its bound or missing-name users.
    Name {
        /// Identity of the affected name.
        key: NameKey,
        /// Formula nodes that depend on the name.
        dependents: Vec<NodeId>,
    },
    /// A cell the batch sets to an input other than the one it holds in the base snapshot.
    /// `before` is that input, borrowed from the snapshot's page (`None` for an empty cell).
    Cell {
        /// Cell whose authored input may change.
        at: CellKey,
        /// Authored cell input before the edit, when present.
        before: Option<&'r CellInput>,
        /// Formula nodes affected by this cell change.
        dependents: Vec<NodeId>,
    },
    /// A cell the batch sets to the literal it already holds in the base snapshot. No input
    /// changes, but Excel calls the cell's dependents again, a VBA function that receives it as a
    /// Range it never reads among them (EXCEL_CALC_PROBES.md P02/P03; the recalculation probe's
    /// same-input stage).
    Rewrite {
        /// Cell written with its own literal.
        at: CellKey,
        /// Formula nodes that read the cell.
        dependents: Vec<NodeId>,
    },
    /// A cleared area that empties at least one cell holding an input in the base snapshot. Its
    /// dependents are the nodes reading a cell of the area that holds an input in the snapshot
    /// and none after the batch; a node that reads only cells of the area that were already empty
    /// is not among them.
    Area {
        /// Region whose inputs may change.
        area: GridArea,
        /// Formula nodes that read the affected region.
        dependents: Vec<NodeId>,
    },
    /// The cells the published spill of the array formula at `anchor`, which the edit removes,
    /// filled, when that is not the file's area of the array formula (which an `Area` seed
    /// covers). Its dependents are the nodes reading a cell of `area`, which no longer reads as
    /// the formula's result.
    Spill {
        /// Cell anchoring the affected spill.
        anchor: CellKey,
        /// Region affected by the spill change.
        area: GridArea,
        /// Formula nodes affected by the spill change.
        dependents: Vec<NodeId>,
    },
}

/// Why [`prepare_edit`] refused a batch. A refused batch stages and reserves nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrepareError {
    /// The batch, the engine state and the input snapshot are not all at one revision.
    StaleBase {
        /// Revision expected by the authored batch.
        batch: AuthoredRevision,
        /// Authored revision held by the engine.
        engine: AuthoredRevision,
        /// Authored revision of the supplied inputs.
        inputs: AuthoredRevision,
    },
    /// The batch's base is the last revision the counter holds, so the edit has no next one.
    RevisionExhausted,
    /// A pivot refresh could not be staged.
    PivotRefresh {
        /// Index of the refresh operation in the batch.
        operation: usize,
    },
    /// The operation at this index of the batch names a sheet the snapshot does not hold.
    UnknownSheet {
        /// Index of the operation in the batch.
        operation: usize,
        /// Sheet that the operation could not use.
        sheet: SheetId,
    },
    /// The operation at this index inserts or deletes rows or columns or inserts, renames, moves
    /// or removes a sheet, in a batch that also sets or clears cells. A structural edit is staged
    /// without cell operations (L3, dc-m3u): they would name cells before or after it moves them.
    StructuralEdit {
        /// Index of the unsupported operation in the batch.
        operation: usize,
    },
}

impl fmt::Display for PrepareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrepareError::StaleBase {
                batch,
                engine,
                inputs,
            } => write!(
                f,
                "the batch is based on revision {}, the engine state is at {} and the input snapshot at {}",
                batch.get(),
                engine.get(),
                inputs.get()
            ),
            PrepareError::PivotRefresh { operation } => write!(
                f,
                "operation {operation} contains an unmodelled pivot refresh (dc-8wp)"
            ),
            PrepareError::RevisionExhausted => {
                f.write_str("the batch's base revision has no next revision")
            }
            PrepareError::UnknownSheet { operation, sheet } => write!(
                f,
                "operation {operation} names sheet {sheet:?}, which the input snapshot does not hold"
            ),
            PrepareError::StructuralEdit { operation } => write!(
                f,
                "operation {operation} is a structural edit in a batch that also sets or clears cells, which the engine does not stage together"
            ),
        }
    }
}

impl std::error::Error for PrepareError {}

/// The engine's staged share of one authored batch: the node changes and the cell seeds in anchor
/// order, then area/spill seeds and scoped name seeds. It holds the state it was prepared against, so
/// nothing else changes that state until it is committed or dropped. The IDs of the nodes it adds
/// are reserved in the state's allocator; dropping the change without committing it releases
/// them.
#[must_use = "a prepared change applies nothing until commit_edit, and dropping it releases its node IDs"]
#[derive(Debug)]
pub struct PreparedEngineChange<'s, 'r> {
    /// The cells of what-if tables whose own formulas, or row or column values, change.
    tables_touched: Vec<NodeId>,
    tables_behind: crate::table_waits::Reached,
    state: &'s mut EngineState,
    invalidated: Vec<NodeId>,
    /// Those of the reached formulas that the edit reaches only through others; `invalidated` has the rest.
    downstream: Vec<NodeId>,
    /// The formulas whose inputs the batch changes, directly or through others, without what is only
    /// calculated again ([`EngineState::changed_since_opening`]).
    reached: Vec<NodeId>,
    /// The cells the batch changes; `None` when it changes more than cells that a formula may read. For a structural
    /// batch, where the cells that earlier edits changed ([`EngineState::changed_since_opening`]) stand after it.
    areas: Option<Vec<GridArea>>,
    regions: Vec<GridArea>,
    certificate_candidates: BTreeSet<NodeId>,
    schema_changed: bool,
    /// Tables changed, and only the formulas bound to them are bound again.
    table_users_alone: bool,
    base: AuthoredRevision,
    next: AuthoredRevision,
    node_changes: Vec<NodeChange>,
    seeds: Vec<InputSeed<'r>>,
    /// For a structural batch, where each formula node's anchor goes (`None`: its cell or sheet
    /// is deleted).
    moves: Option<Vec<(NodeId, Option<CellKey>)>>,
    /// Formula bindings which embedded an edited definition or watched its scoped spelling.
    names_rebind: Vec<NodeId>,
    names_changed: bool,
    /// The links given another file, with the file.
    relinked_books: Vec<(u32, crate::state::LinkTarget)>,
    /// The batch gives a cell or a style another number format.
    formats_changed: bool,
    /// The batch gives a table another name, place, header, totals row or column.
    tables_changed: bool,
    /// The batch changes the iteration settings (dc-y2o.2): the formulas on a circular reference
    /// become pending when it commits.
    iteration_changed: bool,
    dimensions_pending: Option<BTreeSet<NodeId>>,
    /// The formulas that read rows the batch hides, shows or filters. None of their inputs changes.
    rows_pending: Vec<NodeId>,
    /// Under precision as displayed, the formulas whose cells take another number format.
    rounded_again: Vec<NodeId>,
    pivot_results: Option<crate::pivot::PivotResults>,
}

impl<'r> PreparedEngineChange<'_, 'r> {
    /// For a structural batch, where each formula node's anchor goes, in the order of the old
    /// anchors (`None`: the batch deletes its cell or its sheet); `None` for any other batch.
    pub fn moves(&self) -> Option<&[(NodeId, Option<CellKey>)]> {
        self.moves.as_deref()
    }

    /// The revision the change was prepared against.
    pub fn base(&self) -> AuthoredRevision {
        self.base
    }

    /// The revision the state has after the change commits.
    pub fn next(&self) -> AuthoredRevision {
        self.next
    }

    /// Inspect the formula node changes staged by this edit.
    pub fn node_changes(&self) -> &[NodeChange] {
        &self.node_changes
    }

    /// Whether tables change and only the formulas bound to them are bound again: the others keep their values.
    pub fn binds_table_users_alone(&self) -> bool {
        self.table_users_alone
    }

    /// Inspect the affected inputs and dependency seeds staged by this edit.
    pub fn seeds(&self) -> &[InputSeed<'r>] {
        &self.seeds
    }
}

impl Drop for PreparedEngineChange<'_, '_> {
    fn drop(&mut self) {
        // `commit_edit` empties the list, so only an uncommitted change releases anything.
        for node_change in &self.node_changes {
            if let NodeChange::Added { node, .. } = *node_change {
                let released = self.state.node_ids().release(node);
                debug_assert_eq!(
                    released,
                    Ok(()),
                    "a reserved node ID is live in its allocator"
                );
            }
        }
    }
}

/// Stages the effects of `change` on the graph of `state`, reading the base snapshot `inputs`.
/// The batch, the state and the snapshot must be at one revision. Operations apply in order: a
/// later operation on a cell sees what an earlier one of the batch left there. What a cell holds
/// before the batch is read from the snapshot's page, borrowed and never copied.
///
/// - A cell set to a formula adds a node, or replaces the node already there; a cell set to a
///   literal, or cleared, removes its node.
/// - A cell whose input after the batch differs from its input in the snapshot seeds the nodes
///   that read it ([`InputSeed::Cell`]); a cell set to the literal it already holds changes no
///   input but seeds them too ([`InputSeed::Rewrite`]): Excel calls every dependent of a
///   rewritten cell again (EXCEL_CALC_PROBES.md P02/P03).
/// - A cleared area that empties a cell holding an input in the snapshot seeds the nodes that read
///   a cell it empties, and only those: a node that reads only cells of the area that were
///   already empty is not seeded by the clear. Clearing cells that are already empty seeds
///   nothing.
/// - A cell whose array formula the batch sets or clears seeds the nodes that read a cell of the
///   file's area of the array formula ([`InputSeed::Area`]) and, when the formula is removed, of
///   the area its published spill fills ([`InputSeed::Spill`]): those cells no longer show its
///   result.
/// - Setting a sheet's visibility changes no calculation input and stages nothing, and neither
///   does a skin layout edit.
/// - A structural edit is refused ([`PrepareError::StructuralEdit`]).
///
/// Every refusal comes before anything is reserved. Then the IDs of the added nodes are issued, in
/// anchor order, and held by the returned change.
pub fn prepare_edit<'s, 'r>(
    state: &'s mut EngineState,
    inputs: &'r ModelRoot,
    change: &OpBatch,
) -> Result<PreparedEngineChange<'s, 'r>, PrepareError> {
    prepare_edit_showing(state, inputs, change, &|_| true)
}

/// [`prepare_edit`] for a workbook that may calculate with precision as displayed: `shows_another` tells whether the
/// batch gives a cell another number format than it shows now, which may come from the file.
pub fn prepare_edit_showing<'s, 'r>(
    state: &'s mut EngineState,
    inputs: &'r ModelRoot,
    change: &OpBatch,
    shows_another: &dyn Fn(CellKey) -> bool,
) -> Result<PreparedEngineChange<'s, 'r>, PrepareError> {
    let engine = state.revision();
    if change.base != engine || inputs.revision() != engine {
        return Err(PrepareError::StaleBase {
            batch: change.base,
            engine,
            inputs: inputs.revision(),
        });
    }
    let next = change
        .base
        .checked_next()
        .ok_or(PrepareError::RevisionExhausted)?;

    if let Some(moves) = structural_moves(state, inputs, change)? {
        let invalidated = state.nodes().map(|n| n.id()).collect();
        let mut readers = BTreeSet::new();
        for area in change.operations.iter().filter_map(deleted_area) {
            state.index.dependents_of_area(inputs, area, &mut readers);
        }
        let reached = crate::recalc::edit_closure(state, inputs, readers).members().to_vec();
        let deletes = change.operations.iter().any(|op| deleted_area(op).is_some());
        let areas = (!deletes).then(|| {
            let axis_edits = change.operations.iter().filter_map(|op| match op {
                WorkbookOp::EditAxis(edit) => Some(*edit),
                _ => None,
            });
            let mut areas = state.early_edits.clone();
            for edit in axis_edits {
                areas = areas.into_iter().filter_map(|area| moved_area(edit, area)).collect();
            }
            areas
        });
        let pivot_results = moved_pivot_results(&state.pivot_results, change);
        return Ok(PreparedEngineChange {
            tables_touched: Vec::new(),
            tables_behind: Default::default(),
            invalidated,
            downstream: Vec::new(),
            reached,
            areas,
            regions: Vec::new(),
            certificate_candidates: BTreeSet::new(),
            schema_changed: true,
            table_users_alone: false,
            state,
            base: change.base,
            next,
            node_changes: Vec::new(),
            seeds: Vec::new(),
            moves: Some(moves),
            // A structural commit empties the templates anyway.
            names_rebind: Vec::new(),
            names_changed: false,
            relinked_books: Vec::new(),
            formats_changed: false,
            tables_changed: false,
            iteration_changed: false,
            dimensions_pending: None,
            rows_pending: Vec::new(),
            rounded_again: Vec::new(),
            pivot_results,
        });
    }

    let pivot_results = change
        .operations
        .iter()
        .enumerate()
        .rev()
        .find_map(|(operation, op)| match op {
            WorkbookOp::SetPivots(pivots) => Some((operation, pivots)),
            _ => None,
        })
        .map(|(operation, pivots)| {
            let next_model = change
                .operations
                .iter()
                .rev()
                .find_map(|op| match op {
                    WorkbookOp::SetDataModel(model) => Some(model.as_ref()),
                    _ => None,
                })
                .or_else(|| inputs.definitions().data_model().map(Arc::as_ref));
            for (id, cache) in &pivots.caches.caches {
                if let Some(snapshot) = cache.snapshot.as_deref() {
                    let previous = inputs
                        .definitions()
                        .pivots()
                        .caches
                        .caches
                        .get(id)
                        .and_then(|cache| cache.snapshot.as_deref());
                    if !crate::pivot::valid_model_snapshot(snapshot, next_model, previous, None) {
                        return Err(PrepareError::PivotRefresh { operation });
                    }
                }
            }
            let results =
                crate::pivot::calculate(pivots, crate::CalcTick::new(state.allocate_tick()));
            if results.issues.is_empty() {
                Ok(results)
            } else {
                Err(PrepareError::PivotRefresh { operation })
            }
        })
        .transpose()?;
    // What each cell the batch can change holds after the batch (`None` for empty). A cleared
    // area adds every cell of it that holds an input in the snapshot or a formula node in the
    // state, so a cell is missing here only when the batch leaves it as the snapshot has it.
    let mut after: BTreeMap<CellKey, Option<&CellInput>> = BTreeMap::new();
    let mut cleared = Vec::new();
    // The areas of the array formulas the batch authors.
    let mut authored: Vec<GridArea> = Vec::new();
    // The data tables the batch makes. One that a later operation of the batch meets is not made.
    let mut tables: Vec<DataTable> = Vec::new();
    for (operation, op) in change.operations.iter().enumerate() {
        match op {
            WorkbookOp::SetCell { at, input } => {
                require_sheet(inputs, operation, at.sheet())?;
                after.insert(*at, Some(input));
                tables.retain(|table| !table.area().contains(*at));
            }
            WorkbookOp::Clear { area } => {
                require_sheet(inputs, operation, area.sheet())?;
                for (at, _) in inputs.cells(*area).into_iter().flatten() {
                    after.insert(at, None);
                }
                for at in state.anchors_in(*area) {
                    after.insert(at, None);
                }
                for (at, input) in after.range_mut(area.first()..=area.last()) {
                    if area.contains(*at) {
                        *input = None;
                    }
                }
                cleared.push(*area);
                tables.retain(|table| table.area().intersection(*area).is_none());
            }
            // An authored array formula: its area cleared, then its anchor set.
            WorkbookOp::SetArray { array, input } => {
                let area = inputs.array_entered(array).area();
                require_sheet(inputs, operation, area.sheet())?;
                for (at, _) in inputs.cells(area).into_iter().flatten() {
                    after.insert(at, None);
                }
                for at in state.anchors_in(area) {
                    after.insert(at, None);
                }
                for (at, input) in after.range_mut(area.first()..=area.last()) {
                    if area.contains(*at) {
                        *input = None;
                    }
                }
                cleared.push(area);
                after.insert(array.anchor(), Some(input));
                authored.push(area);
                tables.retain(|table| table.area().intersection(area).is_none());
            }
            // A what-if data table (dc-1u7pt): its area cleared; its cells are nodes, added below.
            WorkbookOp::SetDataTable(table) => {
                let area = table.area();
                require_sheet(inputs, operation, area.sheet())?;
                for (at, _) in inputs.cells(area).into_iter().flatten() {
                    after.insert(at, None);
                }
                for at in state.anchors_in(area) {
                    after.insert(at, None);
                }
                for at in table.cells() {
                    after.insert(at, None);
                }
                cleared.push(area);
                authored.push(area);
                tables.retain(|table| table.area().intersection(area).is_none());
                tables.push(*table);
            }
            WorkbookOp::EditAxis(_) => unreachable!("structural batches are staged above"),
            WorkbookOp::EditSheet(edit) => match edit {
                SheetEdit::SetVisibility { sheet, .. } => {
                    require_sheet(inputs, operation, *sheet)?;
                }
                SheetEdit::Insert { .. }
                | SheetEdit::InsertChartSheet { .. }
                | SheetEdit::Rename { .. }
                | SheetEdit::Move { .. }
                | SheetEdit::Remove { .. } => {
                    unreachable!("structural batches are staged above")
                }
            },
            // A cell format (dc-09v) changes no input and no calculation. A defined name's formula
            // (dc-gf0) changes no cell: a caller that changes one sets the formulas that use the
            // name again in the same batch, which binds them anew.
            WorkbookOp::SetTextSources(_)
            | WorkbookOp::EditSkinLayout(_)
            | WorkbookOp::SetVbaArgumentHelp { .. }
            | WorkbookOp::RetargetExternalBook { .. }
            | WorkbookOp::EditView(_)
            | WorkbookOp::SetFormat { .. }
            | WorkbookOp::SetStyles(_)
            | WorkbookOp::SetPivots(_)
            | WorkbookOp::SetDataModel(_)
            | WorkbookOp::SetTables(_)
            | WorkbookOp::SetNameFormula { .. }
            | WorkbookOp::RestoreNames(_) => {}
            // The iteration settings (dc-y2o.2) change no cell; the formulas on a circular
            // reference become pending when the change is committed.
            WorkbookOp::SetIteration(_) => {}
            WorkbookOp::SetAxisFormat(edit) => require_sheet(inputs, operation, edit.sheet())?,
            WorkbookOp::SetDefaultRowHeight { sheet, .. }
            | WorkbookOp::SetRowsHiddenByDefault { sheet, .. }
            | WorkbookOp::SetDefaultColumnWidth { sheet, .. }
            | WorkbookOp::SetAutoFilter { sheet, .. }
            | WorkbookOp::SetPageSetup { sheet, .. }
            | WorkbookOp::SetTabColor { sheet, .. }
            | WorkbookOp::SetValidations { sheet, .. }
            | WorkbookOp::SetScenarios { sheet, .. }
            | WorkbookOp::SetMerges { sheet, .. }
            | WorkbookOp::SetWatches { sheet, .. }
            | WorkbookOp::SetCharts { sheet, .. }
            | WorkbookOp::SetShapes { sheet, .. }
            | WorkbookOp::SetControls { sheet, .. }
            | WorkbookOp::SetStacking { sheet, .. }
            | WorkbookOp::SetSparklines { sheet, .. }
            | WorkbookOp::SetReviewLinks { sheet, .. }
            | WorkbookOp::SetReviewNotes { sheet, .. }
            | WorkbookOp::SetConditionalRules { sheet, .. }
            | WorkbookOp::SetPaneLayout { sheet, .. }
            | WorkbookOp::SetFrozenPanes { sheet, .. } => require_sheet(inputs, operation, *sheet)?,
        }
    }

    let mut adding = Vec::new();
    let mut kept = Vec::new();
    let mut leaving = BTreeSet::new();
    let mut set_cells = Vec::new();
    let mut rewritten = Vec::new();
    // The cells whose formula is entered again as it was: their readers are no seeds.
    let mut entered_again = Vec::new();
    let mut emptied = BTreeSet::new();
    for (&at, &input) in &after {
        let before = inputs.cell(at);
        let formula = matches!(input, Some(CellInput::Formula(_)))
            || tables.iter().any(|table| table.area().contains(at));
        match (state.node_at(at), formula) {
            (None, true) => adding.push(at),
            (Some(node), true) => {
                leaving.insert(node);
                kept.push(NodeChange::Replaced { node, at });
            }
            (Some(node), false) => {
                leaving.insert(node);
                kept.push(NodeChange::Removed { node, at });
            }
            (None, false) => {}
        }
        if before != input {
            match input {
                Some(_) => set_cells.push((at, before)),
                None => {
                    emptied.insert(at);
                }
            }
        } else if input.is_some() && !formula {
            // A literal written over the same literal; the same formula entered again replaces
            // its node above.
            rewritten.push(at);
        } else if input.is_some() {
            entered_again.push(at);
        }
    }

    // The readers of every cell and area the batch writes, the nodes it removes among them.
    let mut certificate_candidates = Vec::new();
    for at in entered_again {
        state.index.dependents_of_cell(inputs, at, &mut certificate_candidates);
    }
    let mut seeded = |at| {
        let from = certificate_candidates.len();
        state.index.dependents_of_cell(inputs, at, &mut certificate_candidates);
        let mut dependents = certificate_candidates[from..].to_vec();
        dependents.retain(|node| !leaving.contains(node));
        dependents.sort_unstable();
        dependents.dedup();
        dependents
    };
    let mut seeds: Vec<InputSeed<'r>> = set_cells
        .into_iter()
        .map(|(at, before)| InputSeed::Cell { at, before, dependents: seeded(at) })
        .collect();
    seeds.extend(rewritten.into_iter().map(|at| InputSeed::Rewrite { at, dependents: seeded(at) }));
    for area in cleared {
        let empties: Vec<CellKey> = emptied
            .range(area.first()..=area.last())
            .copied()
            .filter(|at| area.contains(*at))
            .collect();
        if !empties.is_empty() {
            seeds.push(InputSeed::Area {
                area,
                dependents: state.dependents_of_emptied(inputs, area, &empties, &leaving),
            });
        }
    }

    // An array formula the batch removes also fills, beside its anchor, the area of its published
    // spill, which the engine decided and the file's area may not hold: the nodes reading those
    // cells are seeded too (the file's area is seeded below).
    for change in &kept {
        let NodeChange::Removed { at, .. } = *change else {
            continue;
        };
        let Some(area) = state.spills.get(at).map(|spill| spill.area()) else {
            continue;
        };
        if inputs
            .definitions()
            .array(at)
            .is_some_and(|array| array.area() == area)
        {
            continue;
        }
        let mut readers = BTreeSet::new();
        state.index.dependents_of_area(inputs, area, &mut readers);
        readers.remove(
            &state
                .node_at(at)
                .expect("a removed node is live until it commits"),
        );
        let dependents: Vec<NodeId> = readers.difference(&leaving).copied().collect();
        if !dependents.is_empty() {
            seeds.push(InputSeed::Spill {
                anchor: at,
                area,
                dependents,
            });
        }
    }

    // An array formula whose anchor the batch sets or clears is gone after it (the model drops
    // it), so the cells it filled beside its anchor, which read as not available, read as what
    // they hold from then on: the nodes reading them are seeded like readers of emptied cells.
    for array in inputs.definitions().arrays() {
        if !after.contains_key(&array.anchor()) {
            continue;
        }
        let area = array.area();
        if area.cell_count() > 1 {
            seeds.push(InputSeed::Area {
                area,
                dependents: state.dependents_of_area(inputs, area, &leaving),
            });
        }
    }

    // Cells merged or unmerged block a spill or let it go, though no input of theirs changes, and so does a table that
    // comes, goes or gets another place: the array formulas that fill them, or would, are placed again (dc-0hs9q;
    // Excel 16.0.20729, engine cases ms-tablespill-*).
    for op in &change.operations {
        let (before, after): (Vec<GridArea>, Vec<GridArea>) = match op {
            WorkbookOp::SetMerges { sheet, areas } => {
                (crate::spill::merged_areas(state, inputs, *sheet).to_vec(), areas.to_vec())
            }
            WorkbookOp::SetTables(next) => (
                inputs.definitions().tables().iter().map(|table| table.area).collect(),
                next.iter().map(|table| table.area).collect(),
            ),
            _ => continue,
        };
        let changed: Vec<GridArea> = before
            .iter()
            .filter(|area| !after.contains(area))
            .chain(after.iter().filter(|area| !before.contains(area)))
            .copied()
            .collect();
        if changed.is_empty() {
            continue;
        }
        let spills = state.spills.iter().map(|spill| (spill.anchor(), spill.area()));
        let blocked = state.blocked_spills.iter().map(|(at, extent)| (*at, *extent));
        for (anchor, area) in spills.chain(blocked) {
            if changed.iter().any(|other| crate::spill::merge_blocks(area, *other))
                && let Some(node) = state.node_at(anchor).filter(|node| !leaving.contains(node))
            {
                seeds.push(InputSeed::Spill {
                    anchor,
                    area,
                    dependents: vec![node],
                });
            }
        }
    }

    // An array formula the batch authors fills its area beside its anchor, whose cells read as
    // not available or as the array's values from then on: the nodes reading them are seeded.
    for area in authored {
        if area.cell_count() > 1 || tables.iter().any(|table| table.area() == area) {
            seeds.push(InputSeed::Area {
                area,
                dependents: state.dependents_of_area(inputs, area, &leaving),
            });
        }
    }

    // Rows that are hidden, shown or filtered: what reads their cells is calculated (SUBTOTAL and AGGREGATE).
    // `B2#` reads its anchor alone, so it keeps its value when another row of the spill is hidden (Excel
    // 16.0.20729, engine cases creator-spillhide-*).
    let mut rows_pending = Vec::new();
    for area in rows_shown_otherwise(state, inputs, change) {
        let dependents = readers_of_rows(state, inputs, area, &leaving);
        rows_pending.extend(dependents.iter().copied());
        seeds.push(InputSeed::Area { area, dependents });
    }
    // A new what-if table tries values in its input cells, so what reads those is calculated (Excel 16.0.20729, engine
    // cases ms-fitpaths-build*, -dname and -dplacein).
    for at in tables.iter().flat_map(DataTable::input_cells) {
        let dependents = state.dependents_of_cell(inputs, at, &leaving);
        rows_pending.extend(dependents.iter().copied());
        seeds.push(InputSeed::Area { area: GridArea::cell(at), dependents });
    }

    let mut node_changes: Vec<NodeChange> = adding
        .into_iter()
        .map(|at| NodeChange::Added {
            node: issue_node_id(state.node_ids()),
            at,
        })
        .chain(kept)
        .collect();
    node_changes.sort_by_key(|node_change| match *node_change {
        NodeChange::Added { at, .. }
        | NodeChange::Replaced { at, .. }
        | NodeChange::Removed { at, .. } => at,
    });
    let dimensions_pending = change
        .operations
        .iter()
        .any(|op| {
            matches!(
                op,
                WorkbookOp::SetDefaultRowHeight { .. }
                    | WorkbookOp::SetRowsHiddenByDefault { .. }
                    | WorkbookOp::SetDataModel(_)
            )
        })
        .then(|| state.nodes().map(|node| node.id()).collect());
    let relinked_books: Vec<_> = change.operations.iter().filter_map(|op| match op {
        WorkbookOp::RetargetExternalBook { number, target } => {
            let mut book = inputs.definitions().external_book(*number)?.clone();
            book.retarget(target.clone());
            Some((*number, crate::state::link_target(&book)))
        }
        _ => None,
    }).collect();
    // What a table's name, `[...]` or a formula inside the table reads is bound to the table's
    // place and columns, so new ones bind every formula again (dc-gxxk3).
    let tables_changed = change
        .operations
        .iter()
        .rev()
        .find_map(|op| match op {
            WorkbookOp::SetTables(next) => Some(next),
            _ => None,
        })
        .is_some_and(|next| {
            let tables = inputs.definitions().tables();
            !crate::read::same_table_bindings(tables, next)
        });
    // Tables that only get another size or other columns leave the formulas alone that name none of them: Excel does not
    // calculate those (16.0.20729, engine cases ms-filterresize-shrink and -regrow).
    let table_users = tables_changed
        .then(|| change.operations.iter().rev().find_map(|op| if let WorkbookOp::SetTables(next) = op { Some(next) } else { None }))
        .flatten()
        .and_then(|next| users_of_tables(state, inputs, change, next));
    let schema_changed = tables_changed && table_users.is_none() || !relinked_books.is_empty() || change.operations.iter().any(|op| {
        matches!(
            op,
            WorkbookOp::SetIteration(_) | WorkbookOp::SetPivots(_) | WorkbookOp::SetDataModel(_)
        )
    });
    // Preview text only. Allocation of a name identity/version belongs to ModelRoot::apply.
    let mut name_after = BTreeMap::<NameKey, Option<&str>>::new();
    let mut name_keys = BTreeSet::new();
    for op in &change.operations {
        let changes: Vec<_> = match op {
            WorkbookOp::SetNameFormula {
                scope,
                name,
                formula,
            } => vec![(NameKey::new(*scope, name), formula.as_deref(), false)],
            WorkbookOp::RestoreNames(names) => names
                .iter()
                .map(|name| {
                    (
                        name.key.clone(),
                        name.records
                            .first()
                            .map(|record| record.definition.formula.as_str()),
                        inputs.definitions().name_table().restoration_changes(name),
                    )
                })
                .collect(),
            _ => continue,
        };
        for (key, formula, record_changed) in changes {
            let before = name_after.get(&key).copied().unwrap_or_else(|| {
                inputs
                    .definitions()
                    .name_table()
                    .lookup_key(&key)
                    .map(|node| node.definition().formula.as_str())
            });
            if record_changed || before != formula {
                name_keys.insert(key.clone());
            }
            name_after.insert(key, formula);
        }
    }
    let mut names_rebind = BTreeSet::new();
    let mut table_roots = BTreeSet::new();
    for key in name_keys {
        let mut users = BTreeSet::new();
        state.index.namespace_dependents(&key, &mut users);
        if let Some(node) = inputs.definitions().name_table().lookup_key(&key) {
            state.index.name_dependents(node.id(), &mut users);
        }
        users.retain(|node| !leaving.contains(node));
        names_rebind.extend(users.iter().copied());
        seeds.push(InputSeed::Name {
            key,
            dependents: users.into_iter().collect(),
        });
    }
    if let Some(mut users) = table_users {
        users.retain(|node| !leaving.contains(node));
        names_rebind.extend(users.iter().copied());
        rows_pending.extend(users.iter().copied());
        table_roots = users;
    } else if tables_changed || !relinked_books.is_empty() {
        // Qualified callable plans embed the path selected by their workbook ordinal.
        names_rebind.extend(state.nodes().map(|node| node.id()));
    }
    // The readers of the cells set are among the candidates already.
    let mut regions: Vec<GridArea> = change
        .operations
        .iter()
        .filter_map(|op| match op {
            // A format is no write: no formula that reads the cell gets another value from it, and one that is rounded
            // to its format is calculated again for itself ([`rounded_again`]).
            // Clearing cells that are blank already changes nothing for their readers, so these aren't calculated:
            // DCOUNT without a field keeps the count it has (Excel 16.0.20729, engine cases ms-dbedit-entered and
            // -beside, where the cell is cleared a second time).
            WorkbookOp::Clear { area } => (after.range(area.first()..=area.last()).any(|(at, _)| area.contains(*at))
                || state.spills().any(|spill| spill.area().intersection(*area).is_some())
                || inputs.definitions().arrays_meeting(*area).next().is_some())
            .then_some(*area),
            WorkbookOp::SetArray { array, .. } => Some(array.area()),
            WorkbookOp::SetDataTable(table) => Some(table.area()),
            _ => None,
        })
        .collect();
    if pivot_results.is_some() {
        for area in inputs
            .definitions()
            .pivots()
            .tables()
            .map(|t| t.area)
            .chain(
                change
                    .operations
                    .iter()
                    .filter_map(|op| {
                        if let WorkbookOp::SetPivots(p) = op {
                            Some(p)
                        } else {
                            None
                        }
                    })
                    .flat_map(|p| p.tables().map(|t| t.area)),
            )
        {
            let mut users = BTreeSet::new();
            state.index.dependents_of_area(inputs, area, &mut users);
            // A formula that the same change removes has nothing to calculate.
            users.retain(|node| !leaving.contains(node));
            seeds.push(InputSeed::Area {
                area,
                dependents: users.into_iter().collect(),
            });
            regions.push(area);
        }
    }
    for region in &regions {
        state
            .index
            .dependents_of_area(inputs, *region, &mut certificate_candidates);
    }
    let set = GridArea::join_all(change.operations.iter().filter_map(|op| match op {
        WorkbookOp::SetCell { at, .. } => Some(GridArea::cell(*at)),
        _ => None,
    }));
    regions.extend(&set);
    let mut roots: std::collections::BTreeSet<NodeId> = seeds
        .iter()
        .flat_map(|seed| match seed {
            InputSeed::Cell { dependents, .. }
            | InputSeed::Rewrite { dependents, .. }
            | InputSeed::Area { dependents, .. }
            | InputSeed::Spill { dependents, .. }
            | InputSeed::Name { dependents, .. } => dependents.iter().copied(),
        })
        .collect();
    roots.extend(node_changes.iter().filter_map(|change| match change {
        NodeChange::Replaced { node, .. } | NodeChange::Removed { node, .. } => Some(*node),
        _ => None,
    }));
    roots.extend(table_roots);
    let rounded_again = rounded_again(state, change, &leaving, shows_another);
    roots.extend(rounded_again.iter().copied());
    let changed: Vec<GridArea> = {
        let changed = change.operations.iter().filter_map(|op| match op {
            WorkbookOp::Clear { area } => Some(*area),
            WorkbookOp::SetArray { array, .. } => Some(array.area()),
            WorkbookOp::SetDataTable(table) => Some(table.area()),
            _ => None,
        });
        set.into_iter().chain(changed).collect()
    };
    let areas = name_after.is_empty().then(|| changed.clone());
    let tables_touched = areas.as_deref().map_or_else(Vec::new, |areas| crate::table_waits::touched(state, inputs, areas));
    // Every calculation of a table that reads itself gives all its cells other values.
    roots.extend(crate::table_waits::of_own_readers(state, inputs, &tables_touched));
    let everything = schema_changed || dimensions_pending.is_some();
    let reached = if !relinked_books.is_empty() {
        state.nodes().map(|n| n.id()).collect()
    } else if everything && !roots.is_empty() {
        crate::recalc::edit_closure(state, inputs, roots.clone()).members().to_vec()
    } else {
        Vec::new()
    };
    if everything {
        roots.extend(state.nodes().map(|n| n.id()));
    }
    let members = if everything {
        crate::recalc::edit_closure(state, inputs, roots.clone())
    } else {
        crate::recalc::edit_closure_kept(state, inputs, &roots)
    };
    let members = members.members().to_vec();
    let reached = if everything { reached } else { members.clone() };
    // A change of a name reaches the tables through the formulas that use it, as one of a cell does.
    let tables_behind = (!everything).then(|| {
        crate::table_waits::behind_another(state, inputs, &changed, &roots, &reached)
    }).unwrap_or_default().with_fresh(crate::table_waits::fresh(state, inputs));
    let (mut invalidated, downstream): (Vec<_>, Vec<_>) =
        members.into_iter().partition(|node| roots.contains(node));
    invalidated.extend(node_changes.iter().filter_map(|change| {
        if let NodeChange::Added { node, .. } = change {
            Some(*node)
        } else {
            None
        }
    }));
    Ok(PreparedEngineChange {
        tables_touched,
        tables_behind,
        invalidated,
        reached,
        downstream,
        areas,
        regions,
        certificate_candidates: certificate_candidates.into_iter().collect(),
        schema_changed,
        table_users_alone: tables_changed && !schema_changed,
        state,
        base: change.base,
        next,
        node_changes,
        seeds,
        moves: None,
        names_rebind: names_rebind.into_iter().collect(),
        names_changed: change.operations.iter().any(|op| {
            matches!(
                op,
                WorkbookOp::SetNameFormula { .. } | WorkbookOp::RestoreNames(_)
            )
        }),
        relinked_books,
        formats_changed: change
            .operations
            .iter()
            .any(|op| matches!(op, WorkbookOp::SetFormat { .. } | WorkbookOp::SetStyles(_))),
        tables_changed,
        dimensions_pending,
        rows_pending,
        rounded_again,
        pivot_results,
        iteration_changed: change.operations.iter().any(|op| {
            matches!(op, WorkbookOp::SetIteration(settings)
                if *settings != inputs.definitions().iteration())
        }),
    })
}

/// The cells `op` deletes with their rows, columns or sheet.
fn deleted_area(op: &WorkbookOp) -> Option<GridArea> {
    let whole = |sheet, rows: (u32, u32), columns: (u32, u32)| {
        let corner = |row, column| CellKey::new(sheet, row, column).ok();
        GridArea::new(corner(rows.0, columns.0)?, corner(rows.1, columns.1)?).ok()
    };
    let (rows, columns) = ((1, calc_value::MAX_ROWS), (1, calc_value::MAX_COLUMNS));
    match op {
        WorkbookOp::EditAxis(edit) if edit.change() == calc_doc_model::AxisChange::Delete => match edit.axis() {
            calc_doc_model::Axis::Rows => whole(edit.sheet(), (edit.first(), edit.last()), columns),
            calc_doc_model::Axis::Columns => whole(edit.sheet(), rows, (edit.first(), edit.last())),
        },
        WorkbookOp::EditSheet(SheetEdit::Remove { sheet }) => whole(*sheet, rows, columns),
        _ => None,
    }
}

/// The formulas that are bound to the place of a table, when `next` has the tables of `inputs` under the same names with
/// other areas or columns: those with a table's name or brackets in their text, or in the text of a name they use. `None`
/// when more than that changes, or the batch moves cells.
fn users_of_tables(state: &EngineState, inputs: &ModelRoot, change: &OpBatch, next: &[calc_doc_model::Table]) -> Option<BTreeSet<NodeId>> {
    let definitions = inputs.definitions();
    let now = definitions.tables();
    let same = |a: &calc_doc_model::Table, b: &calc_doc_model::Table| {
        a.display_name == b.display_name && a.sheet == b.sheet && a.header_rows == b.header_rows && a.totals_rows == b.totals_rows
    };
    if now.len() != next.len()
        || !now.iter().zip(next).all(|(a, b)| same(a, b))
        || change.operations.iter().any(|op| matches!(op, WorkbookOp::SetNameFormula { .. } | WorkbookOp::RestoreNames(_)))
    {
        return None;
    }
    let names: Vec<String> = now.iter().map(|table| table.display_name.to_uppercase()).collect();
    let mentions = |text: &str| {
        let text = text.to_uppercase();
        text.contains('[') || names.iter().any(|name| text.contains(name.as_str()))
    };
    let mut users = BTreeSet::new();
    for node in state.nodes() {
        if let Some(CellInput::Formula(formula)) = inputs.cell(node.anchor())
            && mentions(&formula.text().to_string_lossy())
        {
            users.insert(node.id());
        }
    }
    // A name's users include those that reach it through another name.
    for name in definitions.name_table().nodes() {
        if mentions(&name.definition().formula) {
            state.index.name_dependents(name.id(), &mut users);
        }
    }
    Some(users)
}

/// The last column of `sheet` that holds something, 1 for an empty one.
fn last_used_column(state: &EngineState, inputs: &ModelRoot, sheet: SheetId) -> u32 {
    if let Some((_, column)) = state.filter_reach.filter(|(of, _)| *of == sheet) {
        return column;
    }
    let held = inputs.pages(sheet).into_iter().flatten().flat_map(|page| page.iter().map(|(_, column, _)| column)).max();
    let spills = state.spills.iter().chain(state.cached_arrays.iter()).filter(|spill| spill.anchor().sheet() == sheet);
    held.into_iter().chain(spills.map(|spill| spill.area().last().column())).max().unwrap_or(1)
}

/// What is calculated when the rows of `area` are hidden or shown, but for the formulas in `leaving`.
fn readers_of_rows(state: &EngineState, inputs: &ModelRoot, area: GridArea, leaving: &BTreeSet<NodeId>) -> Vec<NodeId> {
    let mut readers = state.dependents_of_area(inputs, area, leaving);
    readers.retain(|node| !reads_only_spills_from_above(state, *node, area));
    readers
}

impl EngineState {
    /// Makes what reads the rows of `area` pending, for rows that are hidden once more: no edit says so, but Excel
    /// calculates their readers, which may see another filter by now (16.0.20729, engine case ms-filterscope-repeat).
    pub fn rows_hidden_again(&mut self, inputs: &ModelRoot, area: GridArea) {
        let readers: BTreeSet<NodeId> = readers_of_rows(self, inputs, area, &BTreeSet::new()).into_iter().collect();
        let areas = |node| crate::recalc::invalidation_areas(self, inputs, node);
        let readers = crate::recalc::dirty_closure(self, inputs, readers, &areas).members().to_vec();
        self.contract.invalidate(readers.iter().copied());
        self.pending.extend(readers);
    }

    /// [`Self::rows_hidden_again`] for a filter over `list` that is applied once more and changes nothing (Excel
    /// 16.0.20729, engine case cw-filterband-live).
    pub fn filter_applied_again(&mut self, inputs: &ModelRoot, list: GridArea) {
        let sheet = list.sheet();
        let first = CellKey::new(sheet, list.first().row() + 1, 1);
        let last = CellKey::new(sheet, list.last().row(), last_used_column(self, inputs, sheet));
        if let (Ok(first), Ok(last)) = (first, last)
            && let Ok(rows) = GridArea::new(first, last)
        {
            self.rows_hidden_again(inputs, rows);
        }
    }
}

/// Whether all that `node` reads in `rows` is the rest of spills whose anchors are not there, as `B2#` does when
/// only a row below B2 is meant, or the cells that its own result fills.
fn reads_only_spills_from_above(state: &EngineState, node: NodeId, rows: GridArea) -> bool {
    let Some(record) = state.node(node) else { return false };
    // `B2:INDEX(B2#,5)` reads the same cells as `B2#`, and Excel calculates it.
    if matches!(state.bindings.get(&node), Some(Binding::Placed(instance, _)) if instance.plan().joins_references()) {
        return false;
    }
    let (placed, dynamic) = (record.prerequisites().unwrap_or_default(), record.dynamic_prerequisites());
    let anchors = || placed.iter().chain(dynamic).filter_map(|read| match read {
        Prerequisite::Cell(at) if !rows.contains(*at) => Some(*at),
        _ => None,
    });
    !placed.iter().any(|read| read.meets_area(rows))
        && dynamic.iter().filter(|read| read.meets_area(rows)).all(|read| {
            let area = match read {
                Prerequisite::Area(area) => *area,
                Prerequisite::Cell(at) => GridArea::cell(*at),
                _ => return false,
            };
            let own = state.spill(record.anchor()).is_some_and(|spill| spill.area().intersection(area) == Some(area));
            own || anchors().any(|at| state.spill(at).is_some_and(|spill| spill.area() == area))
        })
}

/// The whole rows that a batch hides, shows or gives another height, and all rows of a list whose filter it
/// sets, joined where they touch. A filter counts whole: Excel calculates the readers of the rows that stay too, but
/// not those of the header's row, nor of cells beyond the used columns (16.0.20729, engine cases cw-filterband-*).
fn rows_shown_otherwise(state: &EngineState, inputs: &ModelRoot, change: &OpBatch) -> Vec<GridArea> {
    /// More pieces than this on a sheet are taken together.
    const PIECES: usize = 256;
    let definitions = inputs.definitions();
    let mut rows = BTreeMap::<SheetId, Vec<(u32, u32)>>::new();
    // The sheets on which rows are hidden or shown by hand.
    let mut by_hand = BTreeSet::new();
    let mut add = |area: GridArea| {
        rows.entry(area.sheet()).or_default().push((area.first().row(), area.last().row()));
    };
    let below_header = |area: GridArea| {
        if area.row_count() == 1 {
            return None;
        }
        let first = CellKey::new(area.sheet(), area.first().row() + 1, area.first().column()).ok()?;
        GridArea::new(first, area.last()).ok()
    };
    for op in &change.operations {
        match op {
            WorkbookOp::SetAxisFormat(edit) if edit.axis() == Axis::Rows => {
                let at = |row| CellKey::new(edit.sheet(), row, 1).expect("a row of the sheet");
                let now = definitions.axis_layouts().get(edit.sheet(), Axis::Rows, edit.index());
                // A height or a level alone shows and hides nothing.
                if now.hidden() == edit.format().hidden() && now.collapsed() == 0 && edit.format().collapsed() == 0 && edit.summary_after().is_none() {
                    continue;
                }
                let grouped = [now, edit.format()].iter().any(|row| row.outline_level() > 0 || row.collapsed() > 0);
                by_hand.insert(edit.sheet());
                // A group that opens or closes hides other rows than those the batch names.
                add(if grouped || edit.summary_after().is_some() {
                    GridArea::new(at(1), at(Axis::Rows.size())).expect("one sheet")
                } else {
                    GridArea::cell(at(edit.index()))
                });
            }
            WorkbookOp::SetAutoFilter { sheet, filter } => {
                let now = definitions.auto_filter(*sheet);
                // Rows right below its list that the filter takes in with this command are not among them: what reads
                // only those waits for its next calculation (Excel 16.0.20729, engine cases ms-fillrows-remote-*).
                let next = filter.as_ref().and_then(|next| {
                    let given = match now {
                        Some(now) if now.area.first().row() == next.area.first().row() => now.area.last().row(),
                        _ => next.given_area().last().row(),
                    };
                    let last = CellKey::new(*sheet, next.area.last().row().min(given), next.area.last().column()).ok()?;
                    Some((next, GridArea::new(next.area.first(), last).ok()?))
                });
                let filters = || now.map(|now| (now, now.area)).into_iter().chain(next);
                // Arrows alone hide and show nothing (Excel 16.0.20729).
                if filters().any(|(filter, _)| !filter.arrows_alone()) {
                    filters().filter_map(|(_, area)| below_header(area)).for_each(&mut add);
                }
            }
            WorkbookOp::SetTables(next) => {
                let now = definitions.tables();
                let filtered = |table: &calc_doc_model::Table| {
                    table.filter.as_ref().map(|filter| filter.filtered_rows.clone()).unwrap_or_default()
                };
                // A condition counts though it hides no row (Excel 16.0.20729, engine case filterhide-table-before).
                let conditions = |table: &calc_doc_model::Table| {
                    table.filter.as_ref().map(|filter| filter.columns.clone()).unwrap_or_default()
                };
                let same = |table: &calc_doc_model::Table, others: &[calc_doc_model::Table]| {
                    let (rows, columns) = (filtered(table), conditions(table));
                    rows.is_empty() && columns.is_empty()
                        // A table that gets another size shows the rows that leave it, but what reads only those keeps
                        // its value (Excel 16.0.20729, engine cases ms-filterresize-shrink and filterhide-shrink).
                        || others.iter().any(|other| {
                            let inside = |of: &calc_doc_model::Table| {
                                let last = table.area.last().row().min(other.area.last().row());
                                filtered(of).into_iter().filter(|row| *row <= last).collect::<BTreeSet<_>>()
                            };
                            other.part == table.part && other.sheet == table.sheet && other.area != table.area
                                && other.area.first() == table.area.first()
                                && conditions(other) == columns && inside(other) == inside(table)
                        })
                        || others.iter().any(|other| {
                            // Another table with the same filter says nothing about this one.
                            other.part == table.part && other.sheet == table.sheet && filtered(other) == rows && conditions(other) == columns
                        })
                };
                now.iter().filter(|table| !same(table, next)).filter_map(|table| below_header(table.area)).for_each(&mut add);
                next.iter().filter(|table| !same(table, now)).filter_map(|table| below_header(table.area)).for_each(&mut add);
            }
            _ => {}
        }
    }
    let mut areas = Vec::new();
    for (sheet, mut pieces) in rows {
        pieces.sort_unstable();
        let mut joined: Vec<(u32, u32)> = Vec::new();
        for (first, last) in pieces {
            match joined.last_mut() {
                Some(before) if first <= before.1 + 1 => before.1 = before.1.max(last),
                _ => joined.push((first, last)),
            }
        }
        if joined.len() > PIECES {
            joined = vec![(joined[0].0, joined[joined.len() - 1].1)];
        }
        let right = if by_hand.contains(&sheet) { Axis::Columns.size() } else { last_used_column(state, inputs, sheet) };
        areas.extend(joined.into_iter().map(|(first, last)| {
            let corner = |row, column| CellKey::new(sheet, row, column).expect("a row of the sheet");
            GridArea::new(corner(first, 1), corner(last, right)).expect("one sheet")
        }));
    }
    areas
}

/// The formulas whose own cell a batch gives another number format, when the published results are rounded to
/// the formats their cells show (dc-c9oeh); none otherwise, where a format changes no value. A cell an array fills
/// keeps its value until the array is calculated for another reason (Excel 16.0.20729, dc-v3ikr.45).
fn rounded_again(
    state: &EngineState,
    change: &OpBatch,
    leaving: &BTreeSet<NodeId>,
    shows_another: &dyn Fn(CellKey) -> bool,
) -> Vec<NodeId> {
    let mut styles = false;
    let mut given = BTreeSet::new();
    for op in &change.operations {
        match op {
            WorkbookOp::SetFormat { at, .. } => {
                given.insert(*at);
            }
            WorkbookOp::SetStyles(_) => styles = true,
            _ => {}
        }
    }
    if !state.displayed_precision || !(styles || !given.is_empty()) {
        return Vec::new();
    }
    state
        .nodes()
        .filter(|node| !leaving.contains(&node.id()))
        .filter(|node| (styles || given.contains(&node.anchor())) && shows_another(node.anchor()))
        .map(|node| node.id())
        .collect()
}

/// Where each formula node's anchor goes, the anchor before and its node.
type Moves = Vec<(NodeId, Option<CellKey>)>;

/// For a batch holding a structural edit (rows or columns inserted or deleted, a sheet inserted,
/// renamed, moved or removed), where each formula node's anchor goes; `None` for any other batch.
/// Such a batch may also show or hide sheets and edit the skin layout; a cell operation in it is
/// refused.
fn structural_moves(
    state: &EngineState,
    inputs: &ModelRoot,
    change: &OpBatch,
) -> Result<Option<Moves>, PrepareError> {
    let structural = change.operations.iter().position(|op| {
        matches!(
            op,
            WorkbookOp::EditAxis(_)
                | WorkbookOp::EditSheet(
                    SheetEdit::Insert { .. }
                        | SheetEdit::InsertChartSheet { .. }
                        | SheetEdit::Rename { .. }
                        | SheetEdit::Move { .. }
                        | SheetEdit::Remove { .. }
                )
        )
    });
    let Some(structural) = structural else {
        return Ok(None);
    };
    if change.operations.iter().any(|op| {
        matches!(
            op,
            WorkbookOp::SetCell { .. }
                | WorkbookOp::Clear { .. }
                | WorkbookOp::SetArray { .. }
                | WorkbookOp::SetDataTable(_)
                | WorkbookOp::SetFormat { .. }
                | WorkbookOp::SetTextSources(_)
                | WorkbookOp::SetStyles(_)
                | WorkbookOp::SetPivots(_)
                | WorkbookOp::SetDataModel(_)
                | WorkbookOp::SetTables(_)
                | WorkbookOp::SetNameFormula { .. }
                | WorkbookOp::RestoreNames(_)
                | WorkbookOp::RetargetExternalBook { .. }
                | WorkbookOp::SetIteration(_)
                | WorkbookOp::SetAxisFormat(_)
                | WorkbookOp::SetDefaultRowHeight { .. }
                | WorkbookOp::SetRowsHiddenByDefault { .. }
                | WorkbookOp::SetDefaultColumnWidth { .. }
                | WorkbookOp::SetPageSetup { .. }
                | WorkbookOp::SetTabColor { .. }
                | WorkbookOp::SetValidations { .. }
                | WorkbookOp::SetScenarios { .. }
                | WorkbookOp::SetMerges { .. }
                | WorkbookOp::SetWatches { .. }
                | WorkbookOp::SetCharts {
                    sheet: _,
                    charts: _
                }
                | WorkbookOp::SetShapes { .. }
                | WorkbookOp::SetControls { .. }
                | WorkbookOp::SetStacking { .. }
                | WorkbookOp::SetSparklines { .. }
                | WorkbookOp::SetReviewLinks { .. }
                | WorkbookOp::SetReviewNotes { .. }
                | WorkbookOp::SetConditionalRules { .. }
                | WorkbookOp::SetAutoFilter { .. }
                | WorkbookOp::SetPaneLayout { .. }
                | WorkbookOp::SetFrozenPanes { .. }
        )
    }) {
        return Err(PrepareError::StructuralEdit {
            operation: structural,
        });
    }
    let mut moves: Moves = state
        .by_anchor
        .iter()
        .map(|(at, node)| (*node, Some(*at)))
        .collect();
    let mut tables = inputs.definitions().data_tables().to_vec();
    for (operation, op) in change.operations.iter().enumerate() {
        match op {
            WorkbookOp::SetCell { .. }
            | WorkbookOp::Clear { .. }
            | WorkbookOp::SetArray { .. }
            | WorkbookOp::SetDataTable(_)
            | WorkbookOp::SetFormat { .. }
            | WorkbookOp::SetTextSources(_)
            | WorkbookOp::SetStyles(_)
            | WorkbookOp::SetPivots(_)
            | WorkbookOp::SetDataModel(_)
            | WorkbookOp::SetTables(_)
            | WorkbookOp::SetNameFormula { .. }
            | WorkbookOp::RestoreNames(_)
            | WorkbookOp::SetIteration(_)
            | WorkbookOp::SetAxisFormat(_)
            | WorkbookOp::SetDefaultRowHeight { .. }
            | WorkbookOp::SetRowsHiddenByDefault { .. }
            | WorkbookOp::SetDefaultColumnWidth { .. }
            | WorkbookOp::SetPageSetup { .. }
            | WorkbookOp::SetTabColor { .. }
            | WorkbookOp::SetValidations { .. }
            | WorkbookOp::SetScenarios { .. }
            | WorkbookOp::SetMerges { .. }
            | WorkbookOp::SetWatches { .. }
            | WorkbookOp::SetCharts {
                sheet: _,
                charts: _,
            }
            | WorkbookOp::SetShapes { .. }
            | WorkbookOp::SetControls { .. }
            | WorkbookOp::SetStacking { .. }
            | WorkbookOp::SetSparklines { .. }
            | WorkbookOp::SetReviewLinks { .. }
            | WorkbookOp::SetReviewNotes { .. }
            | WorkbookOp::SetConditionalRules { .. }
            | WorkbookOp::SetAutoFilter { .. }
            | WorkbookOp::SetPaneLayout { .. }
            | WorkbookOp::SetFrozenPanes { .. } => unreachable!("refused above"),
            WorkbookOp::EditAxis(edit) => {
                require_sheet(inputs, operation, edit.sheet())?;
                // A data table whose cells are deleted goes; one that loses an input cell stays, and gives #REF!.
                tables.retain_mut(|table| {
                    let moved = table.moved(|area| moved_area(*edit, area), |at| moved_cell(*edit, at));
                    match moved {
                        Some(moved) => *table = moved,
                        None => {
                            for (_, anchor) in &mut moves {
                                *anchor = anchor.filter(|at| !table.area().contains(*at));
                            }
                        }
                    }
                    moved.is_some()
                });
                for (_, anchor) in &mut moves {
                    *anchor = anchor.and_then(|at| moved_cell(*edit, at));
                }
            }
            WorkbookOp::EditSheet(SheetEdit::Remove { sheet }) => {
                require_sheet(inputs, operation, *sheet)?;
                for (_, anchor) in &mut moves {
                    *anchor = anchor.filter(|at| at.sheet() != *sheet);
                }
            }
            WorkbookOp::EditSheet(
                SheetEdit::Rename { sheet, .. }
                | SheetEdit::Move { sheet, .. }
                | SheetEdit::SetVisibility { sheet, .. },
            ) => require_sheet(inputs, operation, *sheet)?,
            WorkbookOp::EditSheet(
                SheetEdit::Insert { .. } | SheetEdit::InsertChartSheet { .. },
            )
            | WorkbookOp::EditSkinLayout(_)
            | WorkbookOp::SetVbaArgumentHelp { .. }
            | WorkbookOp::RetargetExternalBook { .. }
            | WorkbookOp::EditView(_) => {}
        }
    }
    Ok(Some(moves))
}

/// The cells of the PivotTables where the structural edits of `change` put them; those of deleted rows, columns and sheets
/// go. An edit never comes inside a PivotTable (`ModelRoot::pivots_after_axis_edit`). `None` when there are none.
fn moved_pivot_results(results: &crate::pivot::PivotResults, change: &OpBatch) -> Option<crate::pivot::PivotResults> {
    if results.cells.is_empty() && results.number_formats.is_empty() {
        return None;
    }
    let moved = |at: CellKey| {
        change.operations.iter().try_fold(at, |at, op| match op {
            WorkbookOp::EditAxis(edit) => moved_cell(*edit, at),
            WorkbookOp::EditSheet(SheetEdit::Remove { sheet }) => (at.sheet() != *sheet).then_some(at),
            _ => Some(at),
        })
    };
    Some(crate::pivot::PivotResults {
        cells: results.cells.iter().filter_map(|(at, held)| Some((moved(*at)?, held.clone()))).collect(),
        number_formats: results.number_formats.iter().filter_map(|(at, format)| Some((moved(*at)?, *format))).collect(),
        issues: results.issues.clone(),
    })
}

fn require_sheet(inputs: &ModelRoot, operation: usize, sheet: SheetId) -> Result<(), PrepareError> {
    match inputs.sheet_by_id(sheet) {
        Some(_) => Ok(()),
        None => Err(PrepareError::UnknownSheet { operation, sheet }),
    }
}

/// What a committed change did to the graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitReceipt {
    revision: AuthoredRevision,
    added: Vec<(CellKey, NodeId)>,
    replaced: Vec<NodeId>,
    removed: Vec<NodeId>,
}

impl CommitReceipt {
    /// The state's revision after the commit.
    pub fn revision(&self) -> AuthoredRevision {
        self.revision
    }

    /// Each added node with its anchor, in anchor order.
    pub fn added(&self) -> &[(CellKey, NodeId)] {
        &self.added
    }

    /// The nodes whose formulas were replaced, now unbound.
    pub fn replaced(&self) -> &[NodeId] {
        &self.replaced
    }

    /// The removed nodes, whose IDs are no longer live.
    pub fn removed(&self) -> &[NodeId] {
        &self.removed
    }
}

/// Applies a change [`prepare_edit`] staged: the replaced nodes are unbound, the removed ones
/// deleted with their edges and IDs, the added ones recorded unbound under the IDs reserved for
/// them, and the state moves to the change's next revision. The added and replaced nodes and
/// every seed's dependents become pending, to be calculated by the next recalculation; a removed
/// node's published result stays until the next publication removes it. Nothing can change the
/// state between preparing and committing, because the change holds it, so there is no refusal
/// to return.
pub fn commit_edit(mut change: PreparedEngineChange<'_, '_>) -> CommitReceipt {
    let node_changes = std::mem::take(&mut change.node_changes);
    let state = &mut *change.state;
    if let Some(results) = change.pivot_results.take() {
        state.pivot_results = results;
        state.advance_view();
    }
    state
        .certificate_candidates
        .extend(std::mem::take(&mut change.certificate_candidates));
    let epoch = state.contract.advance();
    let reached = std::mem::take(&mut change.reached);
    if change.moves.is_some()
        && let Some(moved) = &mut change.areas
    {
        state.early_edits = std::mem::take(moved);
    }
    state.inputs_changed(reached, change.areas.take());
    state
        .contract
        .require_at(std::mem::take(&mut change.invalidated), epoch);
    state
        .contract
        .reach_at(std::mem::take(&mut change.downstream), epoch);
    for region in std::mem::take(&mut change.regions) {
        state.contract.write(region, epoch);
    }
    if change.schema_changed {
        state.contract.bindings = epoch;
    }
    state.name_templates_dirty |= change.names_changed;

    // Physical widths and hidden rows affect CELL, SUBTOTAL and AGGREGATE.
    if let Some(pending) = change.dimensions_pending.take() {
        state.contract.invalidate(pending.iter().copied());
        state.pending = pending;
    }
    state.contract.invalidate(std::mem::take(&mut change.rows_pending));
    state.pending.extend(std::mem::take(&mut change.rounded_again));
    state.format_edits += u64::from(change.formats_changed);
    for node in std::mem::take(&mut change.names_rebind) {
        state.rebind_names(node);
    }
    if change.tables_changed || !change.relinked_books.is_empty() {
        state.templates.clear();
        state.plans.evict_expired();
        for (number, target) in std::mem::take(&mut change.relinked_books) {
            state.set_linked_workbook(number, None);
            state.link_targets.insert(number, target);
        }
    }
    // New iteration settings (dc-y2o.2): the formulas the last recalculation found on a circular
    // reference are calculated again under them, except those whose evaluation never met the circle
    // (a blocked spill beside its reader): their results do not depend on the settings.
    if change.iteration_changed {
        let members: Vec<NodeId> =
            state.cycle_members.difference(&state.cycle_unmet).copied().collect();
        state.pending.extend(members);
    }
    if let Some(moves) = change.moves.take() {
        let removed = state.apply_moves(moves);
        state.set_revision(change.next);
        return CommitReceipt {
            revision: change.next,
            added: Vec::new(),
            replaced: Vec::new(),
            removed,
        };
    }
    crate::table_waits::touch(state, std::mem::take(&mut change.tables_touched));
    state.table_waits.wait_behind(std::mem::take(&mut change.tables_behind));
    let mut added = Vec::new();
    let mut replaced = Vec::new();
    let mut removed = Vec::new();
    for node_change in node_changes {
        match node_change {
            NodeChange::Added { node, at } => {
                state.calc_chain = None;
                state.entry_log.push(at);
                state.add_node(node, at);
                state.pending.insert(node);
                state.entered.insert(node);
                added.push((at, node));
            }
            NodeChange::Replaced { node, at } => {
                state.calc_chain = None;
                state.entry_log.push(at);
                state.unbind_node(node);
                state.entered.insert(node);
                replaced.push(node);
            }
            NodeChange::Removed { node, .. } => {
                state.calc_chain = None;
                state.remove_node(node);
                removed.push(node);
            }
        }
    }
    for seed in &change.seeds {
        match seed {
            InputSeed::Cell { dependents, .. }
            | InputSeed::Rewrite { dependents, .. }
            | InputSeed::Area { dependents, .. }
            | InputSeed::Spill { dependents, .. }
            | InputSeed::Name { dependents, .. } => {
                state.pending.extend(dependents.iter().copied());
            }
        }
    }
    state.set_revision(change.next);
    CommitReceipt {
        revision: change.next,
        added,
        replaced,
        removed,
    }
}

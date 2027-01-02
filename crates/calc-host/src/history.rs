//! Undo and redo: each committed edit is one step, recorded with the edits that restore the cells
//! it touched to what they held before it. Undoing a step commits those edits as a new
//! transaction, and redoing it commits the step's own edits again, so every revision the host
//! makes, an undo's included, is a transaction through [`crate::dispatch`] and the authored
//! revision only moves forward.
//!
//! Ported from DnaTreeCalc (commit bf6dfd7) `src/dnatreecalc-host/src/app/dispatcher.rs`
//! (`undo_stack`, `redo_stack`, `RevisionCursorEntry`, `undo_revision`, `redo_revision`,
//! `record_revision_undo_boundary`): two stacks of entries that carry the selection to restore, a
//! new edit clearing the redo stack, and an undo or redo that fails putting its entry back. The
//! legacy entries named OxCalc revisions to navigate back to; calc-host keeps one engine state and
//! commits forward, so an entry here carries the inverse edits instead.

use crate::command::CellEdit;
use calc_doc_model::value::{CellKey, GridArea};
use calc_doc_model::{AxisEdit, CellInput, ModelRoot};
use calc_fml::reference::StructuralEdit;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

pub use calc_doc_model::value::Selection;

/// Why an edit cannot be undone: what it removed that no cell edit can put back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IrreversibleReason {
    /// The edit set or cleared a cell whose content the model does not represent (a rich value, a
    /// data table's cell), so what it held cannot be authored again.
    UnloadedCell,
}

/// An edit that cannot be undone, and the first cell that makes it so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Irreversible {
    /// First affected cell whose original content cannot be restored.
    pub at: CellKey,
    /// Reason the original content cannot be restored.
    pub reason: IrreversibleReason,
}

impl fmt::Display for Irreversible {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.reason {
            IrreversibleReason::UnloadedCell => "a cell whose content is not modelled",
        };
        write!(
            f,
            "the edit removed {what} at row {} column {}, which no cell edit restores",
            self.at.row(),
            self.at.column()
        )
    }
}

/// How the cells got where they are since the workbook was opened: every axis edit, and those edits together with the
/// cuts and shifts of cells, in order.
#[derive(Clone, Debug, Default)]
pub(crate) struct Way {
    pub(crate) axis_edits: Vec<AxisEdit>,
    pub(crate) moves: Vec<StructuralEdit>,
}

impl Way {
    pub(crate) fn of(host: &crate::HostState) -> Self {
        Self { axis_edits: host.axis_edits.clone(), moves: host.moves.clone() }
    }
}

/// What undoes a step.
#[derive(Clone, Debug)]
pub(crate) enum Inverse {
    /// The edits that restore every cell the step touched.
    Edits(Vec<CellEdit>),
    /// The revision before the step, brought back whole ([`crate::command::restore`]), with the
    /// moves of cells that led to it.
    Restore {
        model: Arc<ModelRoot>,
        way: Way,
        source: Option<calc_doc::LoadedWorkbook>,
        /// What the formulas the step deleted showed ([`Inverse::keep_deleted`]).
        deleted: calc_engine::DeletedResults,
    },
    MacroCheckpoint(MacroCheckpoint),
}

impl Inverse {
    /// Keeps what the formulas `edits` delete show in `engine`, for the revision brought back to show it again
    /// before the next calculation (dc-v3ikr.37).
    pub(crate) fn keep_deleted(&mut self, engine: &calc_engine::EngineState, edits: &[CellEdit]) {
        let Inverse::Restore { deleted, .. } = self else {
            return;
        };
        let mut sheets = Vec::new();
        let mut axes = Vec::new();
        for edit in edits {
            match edit {
                CellEdit::Sheet(calc_doc_model::SheetEdit::Remove { sheet }) => sheets.push(*sheet),
                CellEdit::Axis(edit) => axes.push(*edit),
                _ => {}
            }
        }
        *deleted = engine.deleted_results(&|at| {
            sheets.contains(&at.sheet())
                || axes.iter().try_fold(at, |at, edit| calc_doc_model::moved_cell(*edit, at)).is_none()
        });
    }
}

/// The authored workbook and application settings before one imperative macro.
#[derive(Clone, Debug)]
pub(crate) struct MacroCheckpoint {
    pub(crate) model: Arc<ModelRoot>,
    /// What formulas the macro deleted, moved or wrote over showed ([`MacroWrites::keep_shown`]).
    pub(crate) deleted: calc_engine::DeletedResults,
    pub(crate) way: Way,
    pub(crate) calc_mode: Option<calc_doc::CalcMode>,
    pub(crate) enable_events: bool,
    pub(crate) screen_updating: bool,
}

/// A macro records its writes without consuming ordinary undo slots as it runs.
#[derive(Clone, Debug, Default)]
pub(crate) struct MacroWrites {
    cells: BTreeSet<CellKey>,
    ranges: Vec<GridArea>,
    structure: bool,
    /// The edits themselves, for the step of an add-in ([`Self::take_cell_edits`]).
    commits: Vec<Vec<CellEdit>>,
    /// Whether the workbook was under Manual calculation when the macro began, as its checkpoint puts it back.
    manual: bool,
    /// What every formula showed before the macro's first edit that takes one away.
    shown: Option<calc_engine::DeletedResults>,
}

impl MacroWrites {
    /// Before `edits` are committed under Manual calculation: keeps what the formulas show in `engine` when the
    /// edits take one away or move cells, for the checkpoint to show it again (dc-v3ikr.40).
    fn keep_shown(&mut self, engine: &calc_engine::EngineState, edits: &[CellEdit]) {
        // A value written into a spill takes away what its formula shows.
        let meets = |area| engine.anchors_in(area).next().is_some() || !engine.spill_anchors_meeting(area).is_empty();
        let takes_formula = |edit: &CellEdit| match edit {
            CellEdit::Set { at, .. } => meets(GridArea::cell(*at)),
            CellEdit::Clear { area } => meets(*area),
            CellEdit::SetArray { array, .. } => meets(array.area()),
            CellEdit::SetDataTable(table) => meets(table.area()),
            CellEdit::Merges { areas, .. } => areas.iter().any(|area| meets(*area)),
            CellEdit::Sheet(calc_doc_model::SheetEdit::Remove { .. }) | CellEdit::Axis(_) => true,
            _ => false,
        };
        if self.shown.is_none() && edits.iter().any(takes_formula) {
            self.shown = Some(engine.deleted_results(&|_| true));
        }
    }

    /// What [`Self::keep_shown`] kept.
    pub(crate) fn take_shown(&mut self) -> calc_engine::DeletedResults {
        self.shown.take().unwrap_or_default()
    }

    /// Whether a cell may stand elsewhere than before the macro.
    pub(crate) fn moves_cells(&self) -> bool {
        self.structure
    }

    fn record(&mut self, edits: &[CellEdit]) {
        for edit in edits {
            let area = match edit {
                CellEdit::Set { at, .. } | CellEdit::SetFormat { at, .. } => GridArea::cell(*at),
                CellEdit::Clear { area } => *area,
                CellEdit::SetArray { array, .. } => array.area(),
                CellEdit::SetDataTable(table) => table.area(),
                _ => {
                    self.structure = true;
                    continue;
                }
            };
            if area.cell_count() == 1 {
                let key = area.first();
                if !self.ranges.iter().any(|range| range.contains(key)) {
                    self.cells.insert(key);
                }
                continue;
            }
            let mut uncovered = vec![area];
            for range in &self.ranges {
                uncovered = uncovered
                    .into_iter()
                    .flat_map(|piece| piece.subtract(*range))
                    .collect();
                if uncovered.is_empty() {
                    break;
                }
            }
            if !uncovered.is_empty() {
                self.cells.retain(|key| !area.contains(*key));
                self.ranges.extend(uncovered);
            }
        }
    }

    /// The writes as one edit, when all they did is give single cells their content or format, or when there was
    /// one edit of cells alone.
    pub(crate) fn take_cell_edits(&mut self) -> Option<Vec<CellEdit>> {
        let mut commits = std::mem::take(&mut self.commits);
        if self.structure || commits.is_empty() {
            return None;
        }
        if commits.len() == 1 {
            return commits.pop();
        }
        // The last content and the last format of each cell stand, in the order they were given.
        let mut later = BTreeSet::new();
        let mut edits = Vec::new();
        for edit in commits.into_iter().flatten().rev() {
            let what = match &edit {
                CellEdit::Set { at, .. } => (*at, false),
                CellEdit::SetFormat { at, .. } => (*at, true),
                _ => return None,
            };
            if later.insert(what) {
                edits.push(edit);
            }
        }
        edits.reverse();
        Some(edits)
    }

    pub(crate) fn finish(self) -> (u64, Vec<calc_session_types::Target>) {
        use calc_session_types::{
            SourceRef, Target,
            grid::{Area, Sheet},
        };

        let count = self.cells.len() as u64
            + self
                .ranges
                .iter()
                .map(|range| range.cell_count())
                .sum::<u64>();
        let mut sheets: BTreeMap<Sheet, Vec<Area>> = BTreeMap::new();
        for area in self
            .ranges
            .into_iter()
            .chain(self.cells.into_iter().map(GridArea::cell))
        {
            let entries = sheets.entry(Sheet::of(area.sheet())).or_default();
            if entries.len() <= 32 {
                entries.push(Area::of(area));
            }
        }
        let mut targets: Vec<_> = sheets
            .into_iter()
            .map(|(sheet, areas)| {
                Target::Source(if areas.len() > 32 {
                    SourceRef::Sheet(sheet)
                } else {
                    SourceRef::Cells { sheet, areas }
                })
            })
            .collect();
        if self.structure || targets.is_empty() {
            targets.push(Target::Source(SourceRef::Workbook));
        }
        (count, targets)
    }
}

/// What a window shows: the cells selected on a worksheet, or a chart sheet, which has no cells.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shown {
    pub(crate) selection: Selection,
    pub(crate) chart: Option<calc_doc_model::value::SheetId>,
}

impl From<Selection> for Shown {
    fn from(selection: Selection) -> Self {
        Self { selection, chart: None }
    }
}

/// One undo step: a committed edit, the edits that undo it, and what the window showed before and after.
#[derive(Clone, Debug)]
pub(crate) struct Step {
    pub(crate) skin: Option<calc_session_types::HistoryEntry>,
    pub(crate) forward: Vec<CellEdit>,
    pub(crate) coordinates: Vec<calc_fml::reference::StructuralEdit>,
    pub(crate) imported: Option<calc_doc::LoadedWorkbook>,
    pub(crate) inverse: Result<Inverse, Irreversible>,
    pub(crate) before: Shown,
    pub(crate) after: Shown,
    /// What the formulas in the cells the step writes showed before it was last committed or undone: undoing or
    /// redoing it shows that again under Manual calculation ([`shown_where`], dc-v3ikr.42).
    pub(crate) taken: calc_engine::DeletedResults,
    /// The formulas whose value the step takes away, by the cells they stood in before it: a spill that it blocks fills
    /// none of the cells it writes any more.
    pub(crate) lost: Vec<CellKey>,
    /// Displayed precision was turned on since the step was made, which rounded constants for good
    /// ([`History::rounded`]).
    pub(crate) rounded: bool,
    /// Its formulas with links as they were written before something in the other workbooks was deleted.
    pub(crate) links: Vec<crate::link_positions::StepText>,
}

impl Step {
    /// How many cells it keeps in memory, on both of its ways.
    fn cells_kept(&self) -> usize {
        let back = match &self.inverse {
            Ok(Inverse::Edits(edits)) => edits.len(),
            _ => 0,
        };
        1 + self.forward.len() + back + self.lost.len()
    }

    /// Where the cell `at` went in the step.
    pub(crate) fn there(&self, at: CellKey) -> Option<CellKey> {
        let at = axis_edits(&self.forward).try_fold(at, |at, edit| calc_doc_model::moved_cell(edit, at))?;
        self.coordinates.iter().try_fold(at, |at, change| change.cell(at))
    }

    /// Where the cell `at` was before the step.
    pub(crate) fn back(&self, at: CellKey) -> Option<CellKey> {
        let at = self.coordinates.iter().rev().try_fold(at, |at, change| inverse_coordinates(change).cell(at))?;
        let axes: Vec<AxisEdit> = axis_edits(&self.forward).collect();
        axes.iter().rev().try_fold(at, |at, edit| calc_doc_model::moved_cell(inverse_axis(edit), at))
    }

    /// The formulas the step wrote that `held` says nothing of: they have no value of their own to show.
    pub(crate) fn without_value(&self, model: &ModelRoot, held: &[&calc_engine::DeletedResults]) -> Vec<CellKey> {
        if axis_edits(&self.forward).next().is_some() {
            return Vec::new();
        }
        let held: BTreeSet<CellKey> = held.iter().flat_map(|held| held.cells()).collect();
        let mut found = BTreeSet::new();
        for area in GridArea::join_all(touched(&self.forward)) {
            let formulas = model.cells(area).into_iter().flatten().filter(|(_, input)| matches!(input, CellInput::Formula(_)));
            found.extend(formulas.map(|(at, _)| at).filter(|at| !held.contains(at)));
        }
        found.into_iter().collect()
    }

    /// The areas the step wrote.
    pub(crate) fn written(&self) -> Vec<GridArea> {
        touched(&self.forward)
    }
}

fn axis_edits(edits: &[CellEdit]) -> impl Iterator<Item = AxisEdit> + '_ {
    edits.iter().filter_map(|edit| match edit {
        CellEdit::Axis(edit) => Some(*edit),
        _ => None,
    })
}

/// The axis edit that takes `edit` back.
pub(crate) fn inverse_axis(edit: &AxisEdit) -> AxisEdit {
    let change = match edit.change() {
        calc_doc_model::AxisChange::Insert => calc_doc_model::AxisChange::Delete,
        calc_doc_model::AxisChange::Delete => calc_doc_model::AxisChange::Insert,
    };
    AxisEdit::new(edit.sheet(), edit.axis(), change, edit.first(), edit.count()).expect("an inverse of a checked axis edit")
}

/// What the formulas in the cells `edits` write or merge in `model` show in `engine`, those whose spill reaches one of
/// them, and those in `lost`.
pub(crate) fn shown_where(
    engine: &calc_engine::EngineState,
    model: &ModelRoot,
    edits: &[CellEdit],
    lost: &[CellKey],
) -> calc_engine::DeletedResults {
    let mut areas = GridArea::join_all(touched(edits));
    for edit in edits {
        if let CellEdit::Merges { sheet, areas: merges } = edit {
            let before = model.definitions().merges(*sheet).unwrap_or_default();
            areas.extend(merges.iter().filter(|area| !before.contains(area)));
        }
    }
    areas.extend(lost.iter().copied().map(GridArea::cell));
    let spilling: BTreeSet<CellKey> = areas.iter().flat_map(|area| engine.spill_anchors_meeting(*area)).collect();
    areas.extend(spilling.into_iter().map(GridArea::cell));
    engine.results_in(&areas)
}

/// Whether the cells and tables `edits` change can only be brought back together with the rest of the revision before
/// them: an array formula entered over other content, whose cells are then no longer cells of their own, and a table that
/// goes, holds an array in the way of its columns, or has calculated columns, which the checks of an ordinary edit let
/// nobody make in one step (dc-v3ikr.52).
fn only_whole(definitions: &calc_doc_model::Definitions, model: &ModelRoot, edits: &[CellEdit]) -> bool {
    let tables = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Tables(tables) => Some(tables),
        _ => None,
    });
    let areas = GridArea::join_all(touched(edits));
    let formulas_change = tables.is_some_and(|tables| {
        definitions.tables().iter().any(|old| match tables.iter().find(|new| new.part == old.part) {
            None => true,
            Some(new) => {
                *new != *old
                    && [old, new].iter().any(|table| table.column_formulas.iter().any(Option::is_some))
            }
        }) || areas.iter().any(|area| definitions.arrays_meeting(*area).next().is_some())
    });
    let hides_rows = |sheet| definitions.axis_layouts().rows_hidden_by_default(sheet);
    formulas_change
        || edits.iter().enumerate().any(|(place, edit)| match edit {
            CellEdit::SetArray { array, .. } => {
                let area = array.area();
                // Part of an older dynamic array: the model gives that one its own cell alone.
                hides_rows(area.sheet())
                    || definitions.arrays_meeting(area).any(|old| !area.contains(old.anchor()))
                    || array.kind() == calc_doc_model::ArrayKind::Legacy
                        && area.cell_count() > 1
                        && (model.cells(area).into_iter().flatten().next().is_some() || written_in(&edits[..place], area))
            }
            CellEdit::SetDataTable(table) => {
                table.area().cell_count() > 1 && written_in(&edits[..place], table.area())
            }
            // Where rows are hidden by default, what is written in one lists it.
            CellEdit::Set { at, .. } | CellEdit::SetFormat { at, .. } => hides_rows(at.sheet()),
            CellEdit::AutoFilter { sheet, .. } => hides_rows(*sheet),
            CellEdit::AxisFormat(edit) => edit.axis() == calc_doc_model::Axis::Rows && hides_rows(edit.sheet()),
            _ => false,
        })
}

/// Whether `edits` write a cell of `area` one by one, which nobody can clear by itself once it is part of an array or a
/// data table.
fn written_in(edits: &[CellEdit], area: GridArea) -> bool {
    touched(edits).iter().any(|written| written.intersection(area).is_some())
}

/// Undo follows the surviving locations back; it never restores a deleted scope.
pub(crate) fn inverse_coordinates(
    edit: &calc_fml::reference::StructuralEdit,
) -> calc_fml::reference::StructuralEdit {
    use calc_fml::reference::StructuralEdit as E;
    match edit {
        E::ShiftCells { area, down, insert } => E::ShiftCells {
            area: *area,
            down: *down,
            insert: !insert,
        },
        E::MoveCells {
            area,
            to: _,
            source_name,
            target_name,
        } => E::MoveCells {
            area: edit.area(*area).expect("a validated cut fits on the grid"),
            to: area.first(),
            source_name: target_name.clone(),
            target_name: source_name.clone(),
        },
        E::Insert { sheet, axis, first, count } => E::Delete { sheet: *sheet, axis: *axis, first: *first, count: *count },
        E::Delete { sheet, axis, first, count } => E::Insert { sheet: *sheet, axis: *axis, first: *first, count: *count },
        _ => unreachable!("sheet transforms use snapshot history"),
    }
}

/// The areas each edit touches, each once, in order.
pub(crate) fn touched(edits: &[CellEdit]) -> Vec<GridArea> {
    let mut areas: Vec<GridArea> = Vec::new();
    // None is there twice while they are single cells in order, as a block is written.
    let mut seen: Option<std::collections::HashSet<GridArea>> = None;
    for edit in edits {
        let area = match edit {
            CellEdit::Set { at, .. } => GridArea::cell(*at),
            CellEdit::Clear { area } => *area,
            CellEdit::SetArray { array, .. } => array.area(),
            CellEdit::SetDataTable(table) => table.area(),
            CellEdit::AutoFilter { .. }
            | CellEdit::TextSources(_)
            | CellEdit::VbaArgumentHelp { .. }
            | CellEdit::RetargetExternalBook { .. }
            | CellEdit::Pivots(_)
            | CellEdit::DataModel(_)
            | CellEdit::Tables(_)
            | CellEdit::Styles(_)
            | CellEdit::Charts { .. }
            | CellEdit::Shapes { .. }
            | CellEdit::Controls { .. }
            | CellEdit::Stacking { .. }
            | CellEdit::Sparklines { .. }
            | CellEdit::PageSetup { .. }
            | CellEdit::TabColor { .. }
            | CellEdit::Layout(_)
            | CellEdit::View(_)
            | CellEdit::ReviewLinks { .. }
            | CellEdit::ReviewNotes { .. }
            | CellEdit::Validations { .. }
            | CellEdit::Scenarios { .. }
            | CellEdit::Merges { .. }
            | CellEdit::Watches { .. }
            | CellEdit::ConditionalRules { .. }
            | CellEdit::Axis(_)
            | CellEdit::Sheet(_)
            | CellEdit::AxisFormat(_)
            | CellEdit::DefaultRowHeight { .. }
            | CellEdit::RowsHiddenByDefault { .. }
            | CellEdit::DefaultColumnWidth { .. }
            | CellEdit::PaneLayout { .. }
            | CellEdit::FrozenPanes { .. }
            | CellEdit::SetFormat { .. }
            | CellEdit::SetName { .. }
            | CellEdit::RestoreNames(_)
            | CellEdit::SetIteration(_) => continue,
        };
        let follows = areas.last().is_none_or(|last| last.first() < area.first()) && area.cell_count() == 1;
        if seen.is_none() && !follows {
            seen = Some(areas.iter().copied().collect());
        }
        if seen.as_mut().is_none_or(|seen| seen.insert(area)) {
            areas.push(area);
        }
    }
    areas
}

/// The edits that restore every cell `edits` touches to what `model` (the revision they are
/// committed against) holds: each touched area cleared, then each array formula whose anchor an
/// edit touches authored again over its area, then each cell of the touched areas and of those
/// arrays' areas that held an input set to it again (re-authoring an array clears its area, a
/// value blocking a dynamic array's spill included), then each cell format an edit sets returned to
/// the one the cell held, and each defined name an edit sets to the formula it held (the formulas
/// that use it are among the cells the edits set, so they are set again), and the iteration
/// settings to those the workbook held when an edit sets them (dc-y2o.2). Refused when an edit
/// touches an unloaded cell, whose content no edit authors.
pub(crate) fn inverse(
    model: &Arc<ModelRoot>,
    way: &Way,
    edits: &[CellEdit],
) -> Result<Inverse, Irreversible> {
    // A structural edit drops what it deletes and the references to it: the revision before it
    // is brought back whole.
    if only_whole(model.definitions(), model, edits)
        || (!model.definitions().text_sources().is_empty() && !touched(edits).is_empty())
        || edits.iter().any(|edit| {
            matches!(
                edit,
                CellEdit::TextSources(_)
                    | CellEdit::VbaArgumentHelp { .. }
                    | CellEdit::RetargetExternalBook { .. }
                    | CellEdit::Merges { .. }
                    | CellEdit::Axis(_)
                    | CellEdit::Layout(_)
                    | CellEdit::Sheet(
                        calc_doc_model::SheetEdit::Insert { .. }
                            | calc_doc_model::SheetEdit::InsertChartSheet { .. }
                            | calc_doc_model::SheetEdit::Rename { .. }
                            | calc_doc_model::SheetEdit::Move { .. }
                            | calc_doc_model::SheetEdit::Remove { .. }
                    )
            )
        })
    {
        return Ok(Inverse::Restore {
            model: Arc::clone(model),
            way: way.clone(),
            source: None,
            deleted: Default::default(),
        });
    }
    let written = touched(edits);
    let areas = GridArea::join_all(written.iter().copied());
    let definitions = model.definitions();
    let mut arrays = Vec::new();
    for area in &areas {
        for array in definitions
            .arrays_meeting(*area)
            .filter(|array| area.contains(array.anchor()))
        {
            if !arrays.contains(array) {
                arrays.push(*array);
            }
        }
        // The cells of a data table are calculated from it, and the table is made again.
        let lost = definitions.unloaded_in(*area).find(|(at, why)| {
            !matches!(why, calc_doc_model::UnloadedCell::DataTable) || definitions.data_table_containing(*at).is_none()
        });
        if let Some((at, _)) = lost {
            return Err(Irreversible {
                at,
                reason: IrreversibleReason::UnloadedCell,
            });
        }
    }
    // The inputs to put back: those of the touched areas, and those of each array formula's area
    // that is authored again, which re-authoring it clears (a value in a dynamic array's area,
    // which blocks its spill, lies outside the touched areas when only the anchor was edited).
    let restored = arrays.iter().map(|array| array.area());
    let cells = areas.into_iter().chain(restored).flat_map(|area| model.cells(area).into_iter().flatten());
    let mut prior: BTreeMap<_, _> = cells.map(|(at, input)| (at, input.clone())).collect();
    // A file holds the #SPILL! of a pivot without room in its cell; the pivot shows it, and no command can write it.
    prior.retain(|at, input| {
        !matches!(input, CellInput::Error(_)) || !definitions.pivots().tables().any(|table| table.collapsed && table.area.contains(*at))
    });
    let mut inverse: Vec<CellEdit> = written
        .into_iter()
        .map(|area| CellEdit::Clear { area })
        .collect();
    // What stands on a table by its name lets go when the table goes.
    let on_tables = model.view_part().anchors().any(|anchor| matches!(anchor.named_target(), Some(calc_doc_model::NamedTarget::Table { .. })));
    let on_charts = model.view_part().anchors().any(|anchor| anchor.object_target().is_some());
    if edits.iter().any(|edit| matches!(edit, CellEdit::View(_))
        || on_charts && matches!(edit, CellEdit::Charts { .. })
        || on_tables && matches!(edit, CellEdit::Tables(_) | CellEdit::Axis(_) | CellEdit::Sheet(calc_doc_model::SheetEdit::Remove { .. })))
    {
        inverse.push(CellEdit::View(model.view_part().clone()));
    }
    for array in &arrays {
        let Some(CellInput::Formula(formula)) = prior.remove(&array.anchor()) else {
            unreachable!("a model's array formula's anchor holds its formula");
        };
        inverse.push(CellEdit::SetArray {
            array: *array,
            formula,
        });
    }
    for table in definitions.data_tables() {
        if inverse.iter().any(|edit| matches!(edit, CellEdit::Clear { area } if area.intersection(table.area()).is_some())) {
            inverse.push(CellEdit::SetDataTable(*table));
        }
    }
    inverse.extend(
        prior
            .into_iter()
            .map(|(at, input)| CellEdit::Set { at, input }),
    );
    if edits.iter().any(|e| matches!(e, CellEdit::DataModel(_))) {
        if let Some(model) = definitions.data_model() {
            inverse.push(CellEdit::DataModel(model.clone()));
        }
    }
    // A clear of a pivot's whole output removes the pivot (command.rs); undo brings the definitions back.
    if edits.iter().any(|e| matches!(e, CellEdit::Pivots(_)))
        || !crate::pivot::cleared_outputs(
            definitions.pivots(),
            edits.iter().filter_map(|e| match e {
                CellEdit::Clear { area } => Some(*area),
                _ => None,
            }),
        )
        .is_empty()
    {
        inverse.push(CellEdit::Pivots(definitions.pivots().clone()));
    }
    if edits.iter().any(|e| matches!(e, CellEdit::Tables(_))) {
        inverse.push(CellEdit::Tables(definitions.tables().to_vec()));
    }
    let mut filters = BTreeSet::new();
    for edit in edits {
        if let CellEdit::AutoFilter { sheet, .. } = edit
            && filters.insert(*sheet)
        {
            inverse.push(CellEdit::AutoFilter {
                sheet: *sheet,
                filter: definitions.auto_filter(*sheet).cloned(),
            });
        }
    }
    let mut validations = BTreeSet::new();
    for edit in edits {
        if let CellEdit::Validations { sheet, .. } = edit
            && validations.insert(*sheet)
        {
            inverse.push(CellEdit::Validations {
                sheet: *sheet,
                rules: definitions.validations(*sheet).to_vec(),
            });
        }
    }
    for edit in edits {
        if let CellEdit::Watches { sheet, .. } = edit {
            inverse.push(CellEdit::Watches { sheet: *sheet, cells: definitions.watches(*sheet).to_vec() });
        }
    }
    let mut page_sheets = BTreeSet::new();
    let mut scenario_sheets = BTreeSet::new();
    for edit in edits {
        if let CellEdit::Scenarios { sheet, .. } = edit
            && scenario_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::Scenarios {
                sheet: *sheet,
                records: definitions.scenarios(*sheet).cloned(),
            });
        }
    }
    for edit in edits {
        if let CellEdit::PageSetup { sheet, .. } = edit
            && page_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::PageSetup {
                sheet: *sheet,
                setup: definitions.page_setup(*sheet),
            });
        }
    }
    let mut colored = BTreeSet::new();
    for edit in edits {
        if let CellEdit::TabColor { sheet, .. } = edit
            && colored.insert(*sheet)
        {
            inverse.push(CellEdit::TabColor {
                sheet: *sheet,
                color: definitions.tab_color(*sheet).cloned(),
            });
        }
    }
    let mut chart_sheets = BTreeSet::new();
    for edit in edits {
        if let CellEdit::Charts { sheet, .. } = edit
            && chart_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::Charts {
                sheet: *sheet,
                charts: definitions.charts(*sheet).to_vec(),
            });
        }
    }
    // The slicers of a table or a column go with it.
    let tables = edits.iter().rev().find_map(|edit| if let CellEdit::Tables(tables) = edit { Some(tables) } else { None });
    let (lost_sheets, lost_caches) = tables.map(|tables| definitions.lost_slicers(tables)).unwrap_or_default();
    let mut shape_sheets = BTreeSet::new();
    for sheet in lost_sheets {
        shape_sheets.insert(sheet);
        inverse.push(CellEdit::Shapes { sheet, shapes: definitions.shapes(sheet).to_vec() });
    }
    for edit in edits {
        if let CellEdit::Shapes { sheet, .. } = edit
            && shape_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::Shapes {
                sheet: *sheet,
                shapes: definitions.shapes(*sheet).to_vec(),
            });
        }
    }
    let mut control_sheets = BTreeSet::new();
    for edit in edits {
        if let CellEdit::Controls { sheet, .. } = edit
            && control_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::Controls {
                sheet: *sheet,
                controls: definitions.controls(*sheet).to_vec(),
            });
        }
    }
    let mut stacking_sheets = BTreeSet::new();
    for edit in edits {
        if let CellEdit::Stacking { sheet, .. } = edit
            && stacking_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::Stacking {
                sheet: *sheet,
                order: definitions.stacking(*sheet).to_vec(),
            });
        }
    }
    let mut sparkline_sheets = BTreeSet::new();
    for edit in edits {
        if let CellEdit::Sparklines { sheet, .. } = edit
            && sparkline_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::Sparklines {
                sheet: *sheet,
                groups: definitions.sparklines(*sheet).to_vec(),
            });
        }
    }
    let mut link_sheets = BTreeSet::new();
    for edit in edits {
        if let CellEdit::ReviewLinks { sheet, .. } = edit
            && link_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::ReviewLinks {
                sheet: *sheet,
                links: definitions.review_links(*sheet).to_vec(),
            });
        }
    }
    let mut reviews = BTreeSet::new();
    for edit in edits {
        if let CellEdit::ReviewNotes { sheet, .. } = edit
            && reviews.insert(*sheet)
        {
            inverse.push(CellEdit::ReviewNotes {
                sheet: *sheet,
                notes: definitions.review_notes(*sheet).to_vec(),
            });
        }
    }
    let mut conditional = BTreeSet::new();
    for edit in edits {
        if let CellEdit::ConditionalRules { sheet, .. } = edit
            && conditional.insert(*sheet)
        {
            inverse.push(CellEdit::ConditionalRules {
                sheet: *sheet,
                rules: definitions.conditional_rules(*sheet).to_vec(),
            });
        }
    }
    if edits.iter().any(|e| matches!(e, CellEdit::Styles(_))) {
        inverse.push(CellEdit::Styles(Arc::clone(definitions.styles())));
    }
    let mut formatted = BTreeSet::new();
    let mut panes = BTreeSet::new();
    let mut dimensioned = BTreeSet::new();
    let mut default_height_sheets = BTreeSet::new();
    let mut default_width_sheets = BTreeSet::new();
    for edit in edits {
        if let CellEdit::RowsHiddenByDefault { sheet, .. } = edit {
            let layouts = definitions.axis_layouts();
            inverse.push(CellEdit::RowsHiddenByDefault { sheet: *sheet, hidden: layouts.rows_hidden_by_default(*sheet) });
            // Which rows are listed changes with it.
            for (row, format) in layouts.bands(*sheet, calc_doc_model::Axis::Rows) {
                if dimensioned.insert((*sheet, true, row)) {
                    inverse.extend(
                        calc_doc_model::AxisFormatEdit::new(*sheet, calc_doc_model::Axis::Rows, row, format)
                            .map(CellEdit::AxisFormat),
                    );
                }
            }
        }
        if let CellEdit::AxisFormat(edit) = edit
            && dimensioned.insert((
                edit.sheet(),
                edit.axis() == calc_doc_model::Axis::Rows,
                edit.index(),
            ))
        {
            let old = definitions
                .axis_layouts()
                .get(edit.sheet(), edit.axis(), edit.index());
            inverse.push(CellEdit::AxisFormat({
                let inverse = calc_doc_model::AxisFormatEdit::new(
                    edit.sheet(),
                    edit.axis(),
                    edit.index(),
                    old,
                )
                .expect("a validated band");
                if edit.summary_after().is_some() {
                    inverse.with_summary_after(
                        definitions
                            .axis_layouts()
                            .summary_after(edit.sheet(), edit.axis()),
                    )
                } else {
                    inverse
                }
            }));
        }
        if let CellEdit::DefaultRowHeight { sheet, .. } = edit
            && default_height_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::DefaultRowHeight {
                sheet: *sheet,
                height: definitions.axis_layouts().default_row_height(*sheet),
            });
        }
        if let CellEdit::DefaultColumnWidth { sheet, .. } = edit
            && default_width_sheets.insert(*sheet)
        {
            inverse.push(CellEdit::DefaultColumnWidth {
                sheet: *sheet,
                width: definitions.axis_layouts().default_column_width(*sheet),
            });
        }
        if let CellEdit::FrozenPanes { sheet, .. } | CellEdit::PaneLayout { sheet, .. } = edit
            && panes.insert(*sheet)
        {
            inverse.push(CellEdit::PaneLayout {
                sheet: *sheet,
                layout: definitions.pane_layout(*sheet),
            });
        }
        if let CellEdit::SetFormat { at, .. } = edit
            && formatted.insert(*at)
        {
            inverse.push(CellEdit::SetFormat {
                at: *at,
                format: definitions.cell_format(*at),
            });
        }
    }
    let mut keys: std::collections::BTreeSet<_> = lost_caches.iter()
        .filter(|name| definitions.name_table().lookup(calc_doc_model::NameScope::Workbook, name).is_some())
        .map(|name| calc_doc_model::value::NameKey::new(calc_doc_model::NameScope::Workbook, name)).collect();
    let mut positions = !keys.is_empty();
    for edit in edits {
        match edit {
            CellEdit::SetName {
                name,
                scope,
                formula,
            } => {
                keys.insert(calc_doc_model::value::NameKey::new(*scope, name));
                positions |= formula.is_none();
            }
            CellEdit::RestoreNames(names) => {
                keys.extend(names.iter().map(|name| name.key.clone()));
                positions = true;
            }
            _ => {}
        }
    }
    if !keys.is_empty() {
        inverse.push(CellEdit::RestoreNames(
            definitions
                .name_table()
                .snapshot_keys(&keys.into_iter().collect::<Vec<_>>(), positions),
        ));
    }
    if edits
        .iter()
        .any(|edit| matches!(edit, CellEdit::SetIteration(_)))
    {
        inverse.push(CellEdit::SetIteration(definitions.iteration()));
    }
    // The worksheet's own operation comes last, after the names that went with it.
    for edit in edits {
        if let CellEdit::Sheet(calc_doc_model::SheetEdit::SetVisibility { sheet, .. }) = edit {
            if let Some(entry) = model.sheet_by_id(*sheet) {
                inverse.push(CellEdit::Sheet(calc_doc_model::SheetEdit::SetVisibility {
                    sheet: *sheet,
                    visibility: entry.visibility(),
                }));
            }
        }
    }
    Ok(Inverse::Edits(inverse))
}

/// How many steps, from the latest on, stay within both limits. The latest always does. `kept`: the cells of each.
fn steps_that_fit(kept: impl Iterator<Item = usize>, limit: usize, cells: usize) -> usize {
    let mut sum = 0usize;
    kept.take(limit).enumerate()
        .take_while(|(at, kept)| {
            sum = sum.saturating_add(*kept);
            *at == 0 || sum <= cells
        })
        .count()
}

/// The undo and redo stacks.
#[derive(Clone, Debug)]
pub(crate) struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    limit: usize,
    /// How many cells all undo steps may keep together ([`Step::cells_kept`]).
    cells: usize,
    next_skin_id: u64,
    macro_writes: Option<MacroWrites>,
    /// How many steps were recorded, those that are gone included.
    recorded: u64,
}

impl History {
    /// Lets every edit that Undo or Redo would commit follow what `change` makes of it. It gets whether the edit is one of
    /// Redo with its number, and what the step keeps of its links.
    pub(crate) fn rewrite(&mut self, change: &mut dyn FnMut(&mut CellEdit, (bool, usize), &mut Vec<crate::link_positions::StepText>)) {
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            for (at, edit) in step.forward.iter_mut().enumerate() {
                change(edit, (true, at), &mut step.links);
            }
            if let Ok(Inverse::Edits(edits)) = &mut step.inverse {
                for (at, edit) in edits.iter_mut().enumerate() {
                    change(edit, (false, at), &mut step.links);
                }
            }
        }
    }

    pub(crate) fn new(limit: usize, cells: usize) -> History {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            limit,
            cells,
            next_skin_id: 1,
            macro_writes: None,
            recorded: 0,
        }
    }

    /// The number that the step being written now has: the last one's, or during a macro the one it will become.
    pub(crate) fn step(&self) -> u64 {
        self.recorded + u64::from(self.macro_writes.is_some())
    }

    /// `manual`: whether the workbook is under Manual calculation now.
    pub(crate) fn begin_macro(&mut self, manual: bool) -> bool {
        if self.macro_writes.is_some() {
            return false;
        }
        self.macro_writes = Some(MacroWrites { manual, ..Default::default() });
        true
    }

    pub(crate) fn end_macro(&mut self) -> MacroWrites {
        self.macro_writes
            .take()
            .expect("the macro history scope began")
    }

    /// See [`MacroWrites::keep_shown`]; nothing without a running macro, or when the workbook neither is under `manual`
    /// calculation nor was as the macro began.
    pub(crate) fn keep_shown(&mut self, engine: &calc_engine::EngineState, edits: &[CellEdit], manual: bool) {
        if let Some(writes) = self.macro_writes.as_mut().filter(|writes| manual || writes.manual) {
            writes.keep_shown(engine, edits);
        }
    }

    /// Records a committed edit: it becomes the step an undo takes back, the oldest step is
    /// dropped beyond the limits, and nothing is left to redo.
    pub(crate) fn record(&mut self, mut step: Step) {
        if let Some(writes) = &mut self.macro_writes {
            writes.record(&step.forward);
            writes.structure |= !step.coordinates.is_empty() || step.imported.is_some();
            if !writes.structure {
                writes.commits.push(step.forward);
            }
            return;
        }
        if let Some(entry) = &mut step.skin {
            entry.id = calc_session_types::EntryId(self.next_skin_id);
            self.next_skin_id = self
                .next_skin_id
                .checked_add(1)
                .expect("history identity exhausted");
        }
        self.recorded += 1;
        self.undo.push(step);
        let fits = steps_that_fit(self.undo.iter().map(Step::cells_kept).rev(), self.limit, self.cells);
        self.undo.drain(..self.undo.len() - fits);
        self.redo.clear();
    }

    /// Makes the last two steps one, which Undo takes back to `model`, the workbook before both.
    pub(crate) fn join_last(&mut self, model: Arc<ModelRoot>, way: Way) {
        let Some(second) = self.undo.pop() else { return };
        let Some(first) = self.undo.last_mut() else { return self.undo.push(second) };
        let mut taken = std::mem::take(&mut first.taken);
        taken.join_later(second.taken, &|at| first.back(at));
        first.taken = taken;
        let lost: Vec<CellKey> = second.lost.iter().filter_map(|at| first.back(*at)).collect();
        first.lost.extend(lost);
        first.inverse = match (std::mem::replace(&mut first.inverse, Ok(Inverse::Edits(Vec::new()))), second.inverse) {
            (Err(irreversible), _) | (_, Err(irreversible)) => Err(irreversible),
            (Ok(first), _) if !matches!(first, Inverse::Edits(_)) => Ok(first),
            _ => Ok(Inverse::Restore { model, way, source: None, deleted: Default::default() }),
        };
        first.forward.extend(second.forward);
        first.coordinates.extend(second.coordinates);
        first.after = second.after;
    }

    /// Displayed precision rounded constants for good: an undo or redo of an earlier step leaves them so.
    pub(crate) fn rounded(&mut self) {
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.rounded = true;
        }
    }

    pub(crate) fn pop_undo(&mut self) -> Option<Step> {
        self.undo.pop()
    }

    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub(crate) fn pop_redo(&mut self) -> Option<Step> {
        self.redo.pop()
    }

    /// Puts back a step an undo did not commit.
    pub(crate) fn restore_undo(&mut self, step: Step) {
        self.undo.push(step);
    }

    /// Puts back a step a redo did not commit.
    pub(crate) fn restore_redo(&mut self, step: Step) {
        self.redo.push(step);
    }

    /// A step an undo committed: a redo commits it again.
    pub(crate) fn undone(&mut self, step: Step) {
        self.redo.push(step);
    }

    /// A step a redo committed: an undo takes it back again.
    pub(crate) fn redone(&mut self, step: Step) {
        self.undo.push(step);
    }

    pub(crate) fn skin_entries(
        &self,
    ) -> (Vec<calc_session_types::HistoryEntry>, Vec<calc_session_types::HistoryEntry>) {
        let entries = |steps: &[Step]| {
            steps
                .iter()
                .rev()
                .filter_map(|step| step.skin.clone())
                .collect()
        };
        (entries(&self.undo), entries(&self.redo))
    }

    pub(crate) fn skin_entry_for_restore(&self, redo: bool) -> Option<&calc_session_types::HistoryEntry> {
        let steps = if redo { &self.redo } else { &self.undo };
        steps.last()?.skin.as_ref()
    }

    pub(crate) fn macro_running(&self) -> bool {
        self.macro_writes.is_some()
    }

    pub(crate) fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    pub(crate) fn redo_depth(&self) -> usize {
        self.redo.len()
    }
}

#[cfg(test)]
mod tests {
    use super::steps_that_fit;

    /// dc-9v55h: a hundred steps of any size could fill the memory.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn undo_keeps_fewer_steps_when_they_are_large() {
        let fit = |kept: &[usize]| steps_that_fit(kept.iter().copied(), 4, 100);
        assert_eq!(fit(&[1; 9]), 4);
        assert_eq!(fit(&[40, 40, 40, 1]), 2);
        assert_eq!(fit(&[500, 1]), 1, "the latest can be undone whatever its size");
    }
}

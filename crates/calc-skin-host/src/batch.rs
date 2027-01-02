use crate::{CopiedCells, State, cell, grid_area, invalid, unavailable};
use calc_doc_model::{CellInput, CellText, FiniteNumber, ModelRoot, ScenarioInput, ViewAnchor, WorksheetScenario, WorksheetScenarios};
use calc_host::value::{CellKey, CoreRef, ExcelText, GridArea, SheetId, WorksheetErrorCode};
use calc_host::{
    Axis, CellEdit, CommandError, HostSession, IntentError, PasteArithmetic as HostPasteArithmetic,
    PasteCellOptions, PasteMode, PasteOptionsRefusal, PasteSource, SeriesRefusal, SeriesStep, SortKey, SortOptions, EntryRoute, TypedEntry,
    prepare_column_visibility, prepare_fill_handle, prepare_fill_handle_choice, prepare_filter_toggle, prepare_paste,
    prepare_paste_column_widths,
    prepare_numeric_series, prepare_paste_oriented, prepare_row_visibility, prepare_sort_rows_from,
    search::entry_text,
};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::*;
use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};

pub(crate) fn source_area(area: GridArea) -> SourceRef {
    SourceRef::Cells {
        sheet: Sheet::of(area.sheet()),
        areas: vec![Area::of(area)],
    }
}

pub(crate) fn refusal(error: IntentError) -> Refusal {
    match error {
        IntentError::Irreversible(error) => Refusal::Irreversible {
            reason: error.to_string(),
        },
        error @ IntentError::MacroCheckpointRequired(_) => Refusal::Irreversible {
            reason: error.to_string(),
        },
        IntentError::Command(CommandError::NotModelled { owner, what }) => Refusal::NotModelled {
            owner: owner.into(),
            what: what.into(),
        },
        error => Refusal::Excel {
            reason: error.to_string(),
        },
    }
}

/// What a person may change in `areas` now, by the checks a write of each kind meets.
pub(crate) fn edit_permissions(state: &State, areas: &[Area], active: Key) -> Result<EditPermissions, Refusal> {
    let session = state.session();
    let host = session.host();
    let at = cell(active)?;
    let areas = areas.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
    if areas.is_empty() || !areas.iter().any(|area| area.contains(at)) {
        return Err(invalid("The active cell must be one of the selected cells"));
    }
    for area in &areas {
        crate::query::checked_sheet(host, Sheet::of(area.sheet()))?;
    }
    let read_only = state.read_only;
    // The rule the format plan applies to a person: the sheet's AllowFormattingCells, locked cells or not.
    let format = areas.iter().all(|area| {
        let sheet = area.sheet();
        !host.loaded().sheet(sheet).is_some_and(|loaded| loaded.is_macro_sheet())
            && !host
                .protection_refuses_for(sheet, calc_host::Editor::Person, calc_host::ProtectedEdit::Format)
                .unwrap_or(true)
    });
    Ok(EditPermissions {
        read_only,
        protected: areas.iter().any(|area| host.sheet_contents_protected(area.sheet())),
        entry: !read_only && editability(&session, GridArea::cell(at), true).is_ok(),
        format: !read_only && format,
    })
}

/// Refuse a filter command that the sheet's protection does not allow a person.
pub(crate) fn may_filter(host: &calc_host::HostState, at: CellKey, toggle: bool) -> Result<(), Refusal> {
    if calc_host::filter_protected(host, at.sheet(), toggle) {
        return Err(Refusal::Protected(source_area(GridArea::cell(at))));
    }
    Ok(())
}

/// Refuse an edit of `area` that the sheet's protection does not allow a person.
pub(crate) fn allowed(host: &calc_host::HostState, area: GridArea, edit: calc_host::ProtectedEdit<'_>) -> Result<(), Refusal> {
    if host.protection_refuses(area.sheet(), edit).unwrap_or(true) {
        return Err(Refusal::Protected(source_area(area)));
    }
    Ok(())
}

/// Why Show Details makes no sheet.
pub(crate) fn detail_refusal(refused: calc_host::DetailRefusal) -> Refusal {
    use calc_host::DetailRefusal::{Label, NoValue, Refused};
    match refused {
        NoValue => invalid("Choose a value of the PivotTable"),
        Label => Refusal::NotModelled { owner: "dc-b4k8c".into(), what: "Showing details under this label of a PivotTable".into() },
        Refused(reason) => Refusal::Excel { reason },
    }
}

/// Whether a batch gives a table a row under its last one, and after that only enters cells: a new row with what it holds.
fn new_row_filled(request: &Batch) -> bool {
    let [Change::Model(first), entries @ ..] = &request.changes[..] else { return false };
    matches!(first, ModelChange::ChangeTable { change: calc_skin::TableEdit::Resize(_), .. }
        | ModelChange::ShiftTable { shift: calc_skin::TableShift::RowBelow, .. })
        && entries.iter().all(|change| matches!(change, Change::Model(ModelChange::Enter { .. } | ModelChange::EnterLiteral { .. })))
}

/// The last row of data of a table that gets a row under it: the new row takes its formats and its data validation,
/// which an entry that comes in the same batch must meet as well.
struct RowAbove {
    row: GridArea,
    table: calc_doc_model::Table,
    /// The new row stood empty under the table; otherwise it is inserted.
    joined: bool,
}

impl RowAbove {
    fn of(request: &Batch, host: &calc_host::HostState) -> Option<Self> {
        let at = match &request.changes[0] {
            Change::Model(ModelChange::ChangeTable { at, .. }) => cell(*at).ok()?,
            Change::Model(ModelChange::ShiftTable { selected, .. }) => cell(selected.0).ok()?,
            _ => return None,
        };
        let table = host.model().definitions().tables().iter().find(|table| table.area.contains(at))?;
        let (first, last) = (table.area.first(), table.area.last());
        let end = |column| CellKey::new(first.sheet(), last.row() - table.totals_rows, column).ok();
        let row = GridArea::new(end(first.column())?, end(last.column())?).ok()?;
        Some(Self { row, table: table.clone(), joined: matches!(request.changes[0], Change::Model(ModelChange::ChangeTable { .. })) })
    }

    /// The cell above `at`, a cell of the new row.
    fn like(&self, at: CellKey) -> Option<CellKey> {
        let like = CellKey::new(at.sheet(), self.row.first().row(), at.column()).ok()?;
        (at.row() > like.row() && self.row.contains(like)).then_some(like)
    }
}

/// Whether the rules of data validation let in what the batch entered in `cells`. The entries are judged where they go, in
/// the workbook as they make it: a limit in one field counts for the amount in another, and `=C2` of the row above is
/// `=C3` in a table's new row.
fn judge(host: &calc_host::HostState, after: &Arc<calc_doc_model::ModelRoot>, cells: &BTreeSet<CellKey>, warnings: &mut Vec<String>) -> Result<(), Refusal> {
    let entries: Vec<_> = cells.iter().map(|&at| (at, after.cell(at))).collect();
    host.check_entries_in(after, &entries).iter().try_for_each(|(at, failure)| answer(*at, failure, warnings))
}

/// What a rule says of the entry in `at`: no, or a question to the person.
fn answer(at: CellKey, failure: &calc_host::ValidationFailure, warnings: &mut Vec<String>) -> Result<(), Refusal> {
    if failure.style == calc_host::ErrorStyle::Stop {
        return Err(Refusal::Validation { target: source_area(GridArea::cell(at)), reason: failure.to_string() });
    }
    warn(warnings, failure);
    Ok(())
}

/// A rule that warns or informs lets the entry in once the person has read what it says.
fn warn(warnings: &mut Vec<String>, alert: &calc_host::ValidationFailure) {
    let alert = alert.to_string();
    if !warnings.contains(&alert) {
        warnings.push(alert);
    }
}

/// One worksheet changes, with nothing beside it but what belonged to it: names that go, and documents of views. A
/// Notebook goes with its worksheet in one step of Undo this way.
fn one_sheet(request: &Batch) -> bool {
    let beside = |change: &&Change| matches!(change, Change::Presentation(_) | Change::Model(ModelChange::Name { change: NameChange::Remove { .. }, .. }));
    request.changes.iter().filter(|change| !beside(change)).count() == 1
}

/// What a person's paste of `mode` writes: on a sheet that is protected without "Format cells" the content alone,
/// and nothing for `Formats` (docs/research/protection-2026-12-22/commands.tsv). A program's paste brings the format.
fn person_paste_mode(host: &calc_host::HostState, to: GridArea, mode: PasteMode) -> Option<PasteMode> {
    if !host.protection_refuses_for(to.sheet(), calc_host::Editor::Person, calc_host::ProtectedEdit::Format).unwrap_or(true) {
        return Some(mode);
    }
    match mode {
        PasteMode::Formats => None,
        PasteMode::All | PasteMode::AllSpecial | PasteMode::AllExceptBorders | PasteMode::AllMergingConditionalFormats
        | PasteMode::FormulasAndNumberFormats => Some(PasteMode::Formulas),
        PasteMode::ValuesAndNumberFormats => Some(PasteMode::Values),
        mode => Some(mode),
    }
}

fn editability(session: &HostSession, area: GridArea, entry: bool) -> Result<(), Refusal> {
    let host = session.host();
    if host.model().sheet_by_id(area.sheet()).is_none() {
        return Err(invalid("The worksheet is unavailable"));
    }
    let at = area.first();
    let protected = if entry {
        host.loaded().sheet(at.sheet()).is_some_and(|sheet| sheet.is_macro_sheet())
            || (host.sheet_contents_protected(at.sheet()) && host.cell_is_locked(at))
    } else {
        host.loaded().sheet(at.sheet()).is_some_and(|sheet| sheet.is_macro_sheet())
            || host.protection_refuses(at.sheet(), calc_host::ProtectedEdit::Cells(&[area])).unwrap_or(true)
    };
    if protected {
        return Err(Refusal::Protected(source_area(area)));
    }
    // Excel takes an entry over a spilled value: the array's own formula then shows #SPILL!.
    Ok(())
}

pub(crate) fn rules(session: &HostSession, at: CellKey) -> Result<(), Refusal> {
    editability(session, GridArea::cell(at), true)?;
    let definitions = session.host().model().definitions();
    if definitions.pivots().contains(at) {
        return Err(Refusal::Excel {
            reason: "PivotTable output is read-only".into(),
        });
    }
    if definitions.array_containing(at).is_some_and(|array| {
        array.area().cell_count() > 1
            && !matches!(array.kind(), calc_doc_model::ArrayKind::Dynamic { .. })
    }) {
        return Err(Refusal::Excel {
            reason: "This cell belongs to an array formula".into(),
        });
    }
    Ok(())
}

pub(crate) struct Prepared {
    pub change: PreparedChange,
    pub preview: Preview,
    pub after: Arc<ModelRoot>,
    /// The sheet the commit shows: one it inserts beside another, or unhides.
    pub show: Option<SheetId>,
    /// What is selected on that sheet, where it is not A1.
    pub selection: Option<calc_host::Selection>,
    /// The sheet copy among the edits, whose display settings and protection follow its commit.
    pub copied: Option<calc_host::SheetCopy>,
    /// The change deletes a sheet that holds something, and the person has not accepted that yet.
    pub unconfirmed: bool,
    /// The cells that a paste on one worksheet writes over.
    pub pasted: Option<GridArea>,
    /// Where the formulas of [`PreparedChange::Edits`] are copied, filled or sorted from.
    pub shown_from: Vec<calc_host::ShownFrom>,
}

/// The sheet a page's tab command names. A very hidden sheet has no tab: only a macro reaches it.
fn tab_sheet(host: &calc_host::HostState, sheet: Sheet) -> Result<SheetId, Refusal> {
    let id = crate::query::checked_sheet(host, sheet)?;
    if host.model().sheet_by_id(id).is_some_and(|tab| tab.visibility() == calc_doc_model::SheetVisibility::VeryHidden) {
        return Err(Refusal::Excel {
            reason: "This sheet is very hidden. Only a macro can show or change it.".into(),
        });
    }
    Ok(id)
}

pub(crate) enum PreparedChange {
    Edits(Vec<CellEdit>),
    /// The plan for a single commit, and its edits for a commit inside a proposal group.
    Paste(calc_host::PastePlan, calc_host::SkinMove),
    /// The same cells moved on each sheet of a group.
    Moves(Vec<calc_host::SkinMove>),
}

fn range_properties(
    before: &ModelRoot,
    after: &ModelRoot,
    areas: &[GridArea],
    edits: &[CellEdit],
) -> Vec<ModelPropertyDiff> {
    let mut properties = Vec::new();
    let before = before.definitions();
    let after = after.definitions();
    let formats: BTreeSet<_> = edits
        .iter()
        .filter_map(|edit| match edit {
            CellEdit::SetFormat { at, .. } => Some(*at),
            _ => None,
        })
        .collect();
    for at in formats {
        let old = before.cell_format(at);
        let new = after.cell_format(at);
        if old != new {
            properties.push(ModelPropertyDiff::CellFormat {
                at: Key::of(at),
                before: old,
                after: new,
            });
        }
    }
    if before.styles() != after.styles() {
        properties.push(ModelPropertyDiff::Scope {
            source: SourceRef::Workbook,
            property: ModelProperty::StyleTable,
        });
    }
    let sheets: BTreeSet<_> = areas.iter().map(|area| area.sheet()).collect();
    for sheet in sheets {
        let changes = [
            (ModelProperty::MergedCells, before.merges(sheet) != after.merges(sheet)),
            (
                ModelProperty::ConditionalFormatting,
                before.conditional_rules(sheet) != after.conditional_rules(sheet),
            ),
            (ModelProperty::DataValidation, before.validations(sheet) != after.validations(sheet)),
            (ModelProperty::WatchedCells, before.watches(sheet) != after.watches(sheet)),
            (ModelProperty::Notes, before.review_notes(sheet) != after.review_notes(sheet)),
            (ModelProperty::Hyperlinks, before.review_links(sheet) != after.review_links(sheet)),
        ];
        for (property, changed) in changes {
            if changed {
                properties.push(ModelPropertyDiff::Scope {
                    source: SourceRef::Sheet(Sheet::of(sheet)),
                    property,
                });
            }
        }
    }
    for &area in areas {
        if before.arrays_meeting(area).ne(after.arrays_meeting(area)) {
            properties.push(ModelPropertyDiff::Scope {
                source: source_area(area),
                property: ModelProperty::ArrayFormulas,
            });
        }
        let tables = |held: &calc_doc_model::Definitions| -> Vec<_> {
            held.data_tables().iter().filter(|table| table.area().intersection(area).is_some()).copied().collect()
        };
        if tables(before) != tables(after) {
            properties.push(ModelPropertyDiff::Scope {
                source: source_area(area),
                property: ModelProperty::DataTables,
            });
        }
        let old_text = before.text_sources()
            .range(area.first()..=area.last())
            .filter(|(at, _)| area.contains(**at));
        let new_text = after.text_sources()
            .range(area.first()..=area.last())
            .filter(|(at, _)| area.contains(**at));
        if old_text.ne(new_text) {
            properties.push(ModelPropertyDiff::Scope {
                source: source_area(area),
                property: ModelProperty::RichText,
            });
        }
    }
    properties
}

fn axis_properties(
    before: &ModelRoot,
    after: &ModelRoot,
    edits: &[CellEdit],
) -> Vec<ModelPropertyDiff> {
    let before = before.definitions();
    let after = after.definitions();
    let mut sheets = BTreeMap::<_, ((bool, bool), (bool, bool))>::new();
    let mut outlined = BTreeSet::new();
    for edit in edits {
        if let CellEdit::DefaultColumnWidth { sheet, .. } = edit {
            let width = |root: &calc_doc_model::Definitions| root.axis_layouts().default_column_width(*sheet);
            sheets.entry(*sheet).or_default().1.1 |= width(before) != width(after);
        }
        if let CellEdit::RowsHiddenByDefault { sheet, .. } = edit {
            let hidden = |root: &calc_doc_model::Definitions| root.axis_layouts().rows_hidden_by_default(*sheet);
            sheets.entry(*sheet).or_default().0.0 |= hidden(before) != hidden(after);
        }
        let CellEdit::AxisFormat(edit) = edit else { continue };
        let layout = |root: &calc_doc_model::Definitions| {
            root.axis_layouts().get(edit.sheet(), edit.axis(), edit.index())
        };
        let old = layout(before);
        let new = layout(after);
        let after_detail = |root: &calc_doc_model::Definitions| root.axis_layouts().summary_after(edit.sheet(), edit.axis());
        if old.outline_level() != new.outline_level() || old.collapsed() != new.collapsed() || after_detail(before) != after_detail(after) {
            outlined.insert(edit.sheet());
        }
        let visibility = old.hidden() != new.hidden();
        let size = old.size() != new.size() || old.custom() != new.custom() || old.best_fit() != new.best_fit();
        if visibility || size {
            let (rows, columns) = sheets.entry(edit.sheet()).or_default();
            let (changed_visibility, changed_size) = match edit.axis() {
                Axis::Rows => rows,
                Axis::Columns => columns,
            };
            *changed_visibility |= visibility;
            *changed_size |= size;
        }
    }
    let mut properties = Vec::new();
    for sheet in outlined {
        properties.push(ModelPropertyDiff::Scope {
            source: SourceRef::Sheet(Sheet::of(sheet)),
            property: ModelProperty::Outline,
        });
    }
    for (sheet, ((row_visibility, row_height), (column_visibility, column_width))) in sheets {
        let source = SourceRef::Sheet(Sheet::of(sheet));
        for (property, changed) in [
            (ModelProperty::RowVisibility, row_visibility),
            (ModelProperty::RowHeights, row_height),
            (ModelProperty::ColumnVisibility, column_visibility),
            (ModelProperty::ColumnWidths, column_width),
            (ModelProperty::Charts, before.charts(sheet) != after.charts(sheet)),
            (ModelProperty::Shapes, before.shapes(sheet) != after.shapes(sheet)),
        ] {
            if changed {
                properties.push(ModelPropertyDiff::Scope {
                    source: source.clone(),
                    property,
                });
            }
        }
    }
    properties
}

/// A corner of a note's box as a file counts it, from 0.
fn note_corner(note: Key, corner: calc_skin::NoteCorner) -> Result<[u32; 4], Refusal> {
    let Key(sheet, generation, row, column) = corner.cell;
    if (sheet, generation) != (note.0, note.1) || row == 0 || column == 0 {
        return Err(invalid("Choose a place on the note's own worksheet."));
    }
    Ok([column - 1, corner.dx, row - 1, corner.dy])
}

fn review_action(
    model: &calc_doc_model::ModelRoot,
    at: calc_host::value::CellKey,
    change: &calc_skin::ReviewChange,
) -> Result<calc_host::ReviewAction, Refusal> {
    use calc_host::{ReviewAction, ReviewSource};
    use calc_skin::ReviewChange;

    let existing = |threaded| {
        let mut roots = model.definitions().review_notes(at.sheet()).iter().enumerate()
            .filter(|(_, note)| note.at == at && !note.compatibility)
            .filter(|(_, note)| match note.source.as_ref() {
                Some(ReviewSource::Thread { parent, .. }) => threaded && parent.is_none(),
                _ => !threaded,
            });
        let (index, _) = roots.next().ok_or_else(|| invalid("The note or comment is unavailable."))?;
        if roots.next().is_some() {
            return Err(Refusal::NotModelled {
                owner: "dc-971p.74".into(), what: "Multiple review entries on the same cell".into(),
            });
        }
        Ok(index as u32)
    };
    Ok(match change {
        // The caller leaves it open.
        ReviewChange::NewNote { author, text, shown: _ } => ReviewAction::Create {
            parent: None, threaded: false, author: author.clone(), text: text.clone(), timestamp: String::new(),
        },
        ReviewChange::EditNote { text } => ReviewAction::Edit { index: existing(false)?, text: text.clone() },
        ReviewChange::ShowNote { shown } => ReviewAction::Show { index: existing(false)?, shown: *shown },
        ReviewChange::PlaceNote { from, to } => {
            let sheet = Key::of(at);
            let [left, dx, top, dy] = note_corner(sheet, *from)?;
            let [right, dx2, bottom, dy2] = note_corner(sheet, *to)?;
            ReviewAction::Place { index: existing(false)?, anchor: [left, dx, top, dy, right, dx2, bottom, dy2] }
        }
        ReviewChange::Comment { author, text, timestamp, reply } => ReviewAction::Create {
            parent: if *reply { Some(existing(true)?) } else { None },
            threaded: true, author: author.clone(), text: text.clone(), timestamp: timestamp.clone(),
        },
    })
}

fn prepare_outline(
    state: &State,
    sheet: Sheet,
    rows: bool,
    base: Revision,
    change: calc_host::OutlineChange,
) -> Result<Vec<CellEdit>, Refusal> {
    let command = calc_host::WorkbookCommand::Outline { sheet: sheet.id(), rows, revision: base.0, change };
    state.session().prepare_workbook_command(command).map_err(refusal)
}

fn require_current_model(request: &Batch, current: Revision) -> Result<(), Refusal> {
    let expected = request
        .base
        .ok_or_else(|| invalid("This change requires a workbook revision."))?;
    if expected != current {
        return Err(Refusal::Conflict {
            base: expected,
            conflicts: vec![Target::Source(SourceRef::Workbook)],
            diffs: Vec::new(),
        });
    }
    Ok(())
}

fn series_not_modelled(what: &str) -> Refusal {
    Refusal::NotModelled { owner: "dc-s2xup".into(), what: what.into() }
}

fn fill_axis(from: GridArea, to: GridArea) -> Result<bool, Refusal> {
    let adjacent = |a: (u32, u32), b: (u32, u32)| a.1 + 1 == b.0 || b.1 + 1 == a.0;
    let rows = |area: GridArea| (area.first().row(), area.last().row());
    let columns = |area: GridArea| (area.first().column(), area.last().column());
    if from.sheet() == to.sheet() {
        if columns(from) == columns(to) && adjacent(rows(from), rows(to)) {
            return Ok(true);
        }
        if rows(from) == rows(to) && adjacent(columns(from), columns(to)) {
            return Ok(false);
        }
    }
    Err(invalid("Fill Handle targets must adjoin the selected cells along one axis."))
}

fn selected_autofill(
    host: &calc_host::HostState,
    area: GridArea,
    down: bool,
    lists: &[Vec<String>],
) -> Result<Option<calc_host::PastePlan>, Refusal> {
    if area.cell_count() > calc_host::COPY_LIMIT {
        let reason = calc_host::CopyRefusal::TooLarge { cells: area.cell_count() };
        return Err(Refusal::Excel { reason: reason.to_string() });
    }
    let first = area.first();
    let last = area.last();
    let (span, lines) = if down {
        (area.row_count(), area.column_count())
    } else {
        (area.column_count(), area.row_count())
    };
    let occupied = host.model().cells(area)
        .ok_or_else(|| invalid("The worksheet is unavailable."))?;
    let mut seed_span = 0;
    let mut seed_count = 0u64;
    for (at, input) in occupied {
        if !matches!(input, CellInput::Number(_) | CellInput::Text(_)) {
            return Err(series_not_modelled("Series AutoFill from formulas, TRUE and FALSE, or errors"));
        }
        let offset = if down { at.row() - first.row() } else { at.column() - first.column() };
        seed_span = seed_span.max(offset + 1);
        seed_count += 1;
    }
    if seed_count == 0 {
        return Err(invalid("Enter a starting value for AutoFill."));
    }
    if seed_count != u64::from(seed_span) * u64::from(lines) {
        return Err(series_not_modelled("Series AutoFill with gaps in the starting values"));
    }
    if seed_span == span {
        return Ok(None);
    }
    let key = |row, column| {
        CellKey::new(area.sheet(), row, column).expect("inside the AutoFill selection")
    };
    let (seed_end, destination_start) = if down {
        (
            key(first.row() + seed_span - 1, last.column()),
            key(first.row() + seed_span, first.column()),
        )
    } else {
        (
            key(last.row(), first.column() + seed_span - 1),
            key(first.row(), first.column() + seed_span),
        )
    };
    let from = GridArea::new(first, seed_end).expect("the AutoFill seed rectangle");
    let destination = GridArea::new(destination_start, last).expect("the AutoFill destination rectangle");
    prepare_fill_handle(host, from, destination, down, false, lists)
        .map(Some)
        .map_err(|reason| Refusal::Excel { reason })
}

fn require_formula(
    root: &calc_doc_model::ModelRoot,
    at: CellKey,
    expected_old: &str,
    text: &str,
    base: Revision,
) -> Result<(), Refusal> {
    let input = root.cell(at);
    if !matches!(input, Some(calc_doc_model::CellInput::Formula(_)))
        || entry_text(input) != expected_old
    {
        return Err(Refusal::Conflict {
            base,
            conflicts: vec![Target::Source(source_area(GridArea::cell(at)))],
            diffs: Vec::new(),
        });
    }
    if !text.starts_with('=') {
        return Err(invalid("The replacement must be a formula"));
    }
    Ok(())
}

fn rewrite_run(
    state: &State,
    at: CellKey,
    extent: Area,
    text: &str,
    base: Revision,
) -> Result<(Vec<GridArea>, Vec<CellEdit>), Refusal> {
    let area = grid_area(extent)?;
    if area.column_count() != 1 || !area.contains(at) {
        return Err(invalid("Choose the column run that contains the inspected cell"));
    }
    let mut work = crate::query::QueryWork::new(
        Budget {
            cells: 10_000,
            nodes: 10_000,
            edges: 0,
            bytes: 4 * 1024 * 1024,
            millis: 2_000,
        },
        "Preview the single-cell repair",
    );
    if area.cell_count() > 10_000 {
        work.work(area.cell_count(), 0, 0)?;
    }
    let source = source_area(area);
    let structure = crate::structure::structure(state, &source, &mut work)?;
    let targets = structure
        .runs
        .iter()
        .find(|run| run.extent == extent)
        .map(|run| {
            run.members
                .iter()
                .copied()
                .map(grid_area)
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?
        .filter(|members| members.iter().any(|area| area.contains(at)))
        .ok_or_else(|| Refusal::Conflict {
            base,
            conflicts: vec![Target::Source(source.clone())],
            diffs: Vec::new(),
        })?;
    for target in &targets {
        for row in target.first().row()..=target.last().row() {
            let member = CellKey::new(at.sheet(), row, at.column()).expect("member of the same run");
            rules(&state.session(), member)?;
            if state.session().host().number_format(member) == Some("@") {
                return Err(Refusal::Excel {
                    reason: "A cell in the run is formatted as text".into(),
                });
            }
        }
    }
    let edits = state
        .session()
        .prepare_entries(at, text, &targets)
        .map_err(|error| match error {
            IntentError::Validation(failure) => Refusal::Validation {
                target: source,
                reason: failure.to_string(),
            },
            other => refusal(other),
        })?;
    Ok((targets, edits))
}

fn plan_spill_move(
    state: &State,
    anchor: Key,
    from: Key,
    to: Key,
) -> Result<(GridArea, calc_host::PastePlan), Refusal> {
    let anchor = cell(anchor)?;
    let source = cell(from)?;
    let destination = cell(to)?;
    rules(&state.session(), source)?;
    rules(&state.session(), destination)?;
    let held = state.session(); let host = held.host();
    if host.model().cell(source).is_none() {
        return Err(invalid("Choose an occupied cell to move"));
    }
    let actual = host.spill_area(anchor).filter(|_| host.spill_owner(anchor) == Some(anchor));
    let blocked = host.blocked_spill_area(anchor);
    let (moving, desired) = if source == anchor {
        let intended = actual.or(blocked).ok_or_else(|| invalid("Choose a current dynamic spill"))?;
        (actual.unwrap_or_else(|| GridArea::cell(source)), intended)
    } else {
        let spill = blocked.filter(|area| area.contains(source))
            .ok_or_else(|| invalid("That cell is outside the current blocked spill"))?;
        if spill.contains(destination) {
            return Err(invalid("Move the obstruction outside the intended spill"));
        }
        let area = GridArea::cell(source);
        (area, area)
    };
    let corner = CellKey::new(
        destination.sheet(),
        destination.row() + desired.row_count() - 1,
        destination.column() + desired.column_count() - 1,
    ).map_err(|_| invalid("The destination reaches outside the worksheet"))?;
    let footprint = GridArea::new(destination, corner).expect("same sheet");
    if host.model().cells(footprint).into_iter().flatten().next().is_some()
        || host.model().definitions().unloaded_in(footprint).next().is_some()
    {
        return Err(invalid("The destination is occupied"));
    }
    let excel = |reason| Refusal::Excel { reason };
    calc_host::check_destination(host, footprint, PasteMode::All)
        .map_err(|error| excel(error.to_string()))?;
    let snapshot = calc_host::CopySnapshot::capture(host, moving)
        .map_err(|error| excel(error.to_string()))?;
    let paste = calc_host::prepare_paste(
        host, PasteSource::Snapshot { snapshot: &snapshot, cut: true },
        GridArea::cell(destination), PasteMode::All,
    ).map_err(excel)?;
    let paste = if source == anchor { paste.with_target_selection() } else { paste };
    Ok((moving, paste))
}

fn plan_range_transfer(
    state: &State,
    from: Area,
    to: Area,
    cut: bool,
    contents: Option<PasteContents>,
) -> Result<(GridArea, calc_host::PastePlan, usize), Refusal> {
    let moving = grid_area(from)?;
    let destination = grid_area(to)?;
    if moving == destination
        || (moving.row_count(), moving.column_count()) != (destination.row_count(), destination.column_count())
    {
        return Err(invalid("Choose a different position for the whole range"));
    }
    let mode = match contents {
        None => PasteMode::All,
        Some(PasteContents::Values) => PasteMode::Values,
        Some(PasteContents::Link) => PasteMode::Formulas,
        Some(PasteContents::Special {
            part: PastePart::Formats, transpose: false, skip_blanks: false, arithmetic: None,
        }) => PasteMode::Formats,
        _ => return Err(invalid("Choose Values, Formats, or Link for this range copy")),
    };
    let held = state.session(); let host = held.host();
    let excel = |reason| Refusal::Excel { reason };
    let paste = if contents.is_none() {
        host.prepare_range_drag(moving, destination, cut)
    } else {
        let snapshot = calc_host::CopySnapshot::capture(host, moving)
            .map_err(|error| excel(error.to_string()))?;
        let source = if contents == Some(PasteContents::Link) {
            PasteSource::Link(&snapshot)
        } else {
            PasteSource::Snapshot { snapshot: &snapshot, cut }
        };
        calc_host::prepare_paste(host, source, destination, mode)
    }.map_err(excel)?.with_target_selection();
    let overwritten = if cut { destination.subtract(moving) } else { vec![destination] };
    let occupied = overwritten.into_iter().filter(|_| mode != PasteMode::Formats)
        .map(|area| host.model().cells(area).into_iter().flatten().count())
        .sum();
    Ok((moving, paste, occupied))
}

pub(crate) fn check_group_size(area: GridArea, sheets: usize) -> Result<(), Refusal> {
    let cells = area.cell_count().saturating_mul(sheets as u64);
    if cells > calc_host::COPY_LIMIT {
        return Err(Refusal::Excel { reason: calc_host::CopyRefusal::TooLarge { cells }.to_string() });
    }
    Ok(())
}

/// A copied group cannot be reduced to the active sheet. Validate the full
/// batch before planning any writes, including the expanded single-cell target.
fn check_paste_group(state: &State, request: &Batch, copied: &CopiedCells) -> Result<(), Refusal> {
    let [first, ..] = copied.snapshots.as_ref() else { return Err(invalid("Copy worksheet cells again.")) };
    if request.changes.len() == 1 && copied.snapshots.len() == 1 {
        return Ok(());
    }
    if request.changes.len() == 1 {
        return Err(Refusal::Excel { reason: "You can't paste cells copied from grouped worksheets onto a single sheet.".into() });
    }
    let targets = request.changes.iter().map(|change| match change {
        Change::Model(ModelChange::PasteCopied { copy, to, .. }) if *copy == copied.id => grid_area(*to),
        _ => Err(invalid("Copy worksheet cells again before pasting.")),
    }).collect::<Result<Vec<_>, _>>()?;
    if crate::cell_format::areas_per_sheet(&targets, request.selection_seq.map(|_| state))? != 1 {
        return Err(invalid("Select one paste destination per worksheet."));
    }
    if copied.snapshots.len() > 1 {
        let sheets: Vec<_> = targets.iter().map(|area| area.sheet()).collect();
        calc_host::CopySnapshot::for_group(&copied.snapshots, state.session().host(), &sheets).map_err(|reason| Refusal::Excel { reason: reason.into() })?;
    }
    let expanded = first.target(targets[0]).map_err(|error| Refusal::Excel { reason: error.to_string() })?;
    check_group_size(expanded, targets.len())
}

/// The worksheet of a change that a group of worksheets repeats, planned one sheet after the other: what
/// one sheet's plan replaces for the whole workbook (its styles, its rich text) or rewrites on other
/// sheets has to be there when the next is planned.
fn grouped_sheet(change: &Change) -> Option<SheetId> {
    let Change::Model(change) = change else { return None };
    let one = |areas: &[Area]| {
        let first = areas.first()?.0;
        areas.iter().all(|area| (area.0.0, area.0.1) == (first.0, first.1)).then(|| Sheet(first.0, first.1).id())
    };
    match change {
        ModelChange::MoveRange { from, to, .. } => one(&[*from, *to]),
        ModelChange::PasteCopied { to: area, .. }
        | ModelChange::InsertCells { selected: area, .. }
        | ModelChange::DeleteCells { selected: area, .. }
        | ModelChange::FillRange { selected: area, .. }
        | ModelChange::FillSeries { selected: area, .. }
        | ModelChange::FlashFill { selected: area }
        | ModelChange::ExtendFill { to: area, .. }
        | ModelChange::ExtendFillWithChoice { to: area, .. } => one(&[*area]),
        ModelChange::FormatCells { areas, .. } | ModelChange::MergeAcross { areas } | ModelChange::Clear { areas, .. } | ModelChange::Checkboxes { areas, .. } => one(areas),
        ModelChange::GroupBands { sheet, .. }
        | ModelChange::OutlineDetail { sheet, .. }
        | ModelChange::OutlineLevel { sheet, .. }
        | ModelChange::PageSetup { sheet, .. } => Some(sheet.id()),
        _ => None,
    }
}

/// Whether the change plans from calculated values of its own sheet.
fn reads_values(change: &Change) -> bool {
    matches!(change, Change::Model(
        ModelChange::PasteCopied { contents: PasteContents::Special { arithmetic: Some(_), .. }, .. }
        | ModelChange::FillSeries { .. } | ModelChange::FlashFill { .. }
        | ModelChange::ExtendFill { .. } | ModelChange::ExtendFillWithChoice { .. }
        | ModelChange::FormatCells { .. }
    ))
}

pub(crate) fn prepare(
    state: &mut State,
    request: &Batch,
    copied: Option<&CopiedCells>,
) -> Result<Prepared, Refusal> {
    let [first, rest @ ..] = request.changes.as_slice() else { return prepare_one(state, request, copied, false) };
    let sheets = request.changes.iter().map_while(grouped_sheet).collect::<Vec<_>>();
    if rest.is_empty() || sheets.len() != request.changes.len()
        || rest.iter().any(|change| match (change, first) {
            (Change::Model(a), Change::Model(b)) => std::mem::discriminant(a) != std::mem::discriminant(b),
            _ => true,
        })
        || sheets.iter().collect::<BTreeSet<_>>().len() != sheets.len()
    {
        return prepare_one(state, request, copied, false);
    }
    prepare_grouped(state, request, copied, &sheets)
}

/// Plans one change of a worksheet group on each of its sheets, as one edit of the workbook.
fn prepare_grouped(
    state: &mut State,
    request: &Batch,
    copied: Option<&CopiedCells>,
    sheets: &[SheetId],
) -> Result<Prepared, Refusal> {
    let base = state.stamp();
    state.check_base(request)?;
    require_current_model(request, base.model)?;
    if let Some(seq) = request.selection_seq
        && (seq != state.selection_seq || !state.grouped.iter().map(|sheet| sheet.id()).eq(sheets.iter().copied()))
    {
        return Err(Refusal::StaleSelection);
    }
    if matches!(request.changes[0], Change::Model(ModelChange::PasteCopied { .. })) {
        check_paste_group(state, request, copied.ok_or_else(|| invalid("Copy worksheet cells again before pasting."))?)?;
    }
    let before = state.session().host().model().clone();
    let mut edits = Vec::new();
    let mut moves = Vec::new();
    let mut shown_from = Vec::new();
    let mut preview = Preview {
        base, writes: Vec::new(), properties: Vec::new(), effects: Vec::new(),
        presentation: Vec::new(), warnings: Vec::new(), refusal: None,
    };
    let mut written = BTreeSet::new();
    let mut after = before.clone();
    // Each worksheet gets the cells of one.
    let layers: Option<Vec<std::rc::Rc<[calc_host::CopySnapshot]>>> = copied.filter(|copied| copied.snapshots.len() > 1).map(|copied| {
        calc_host::CopySnapshot::for_group(&copied.snapshots, state.session().host(), sheets).map(|layers| layers.into_iter().map(|cells| std::rc::Rc::from([cells.clone()])).collect())
    }).transpose().map_err(|reason| Refusal::Excel { reason: reason.into() })?;
    for (index, change) in request.changes.iter().enumerate() {
        let mut member = Batch { changes: vec![change.clone()], selection_seq: None, ..request.clone() };
        let snapshots = copied.map(|copied| layers.as_ref().map_or_else(|| copied.snapshots.clone(), |layers| layers[index].clone()));
        let layer = copied.zip(snapshots).map(|(copied, snapshots)| CopiedCells { snapshots, ..*copied });
        let next = if index == 0 {
            prepare_one(state, &member, layer.as_ref(), true)?
        } else {
            let owner = crate::SkinHost::new(state.session().for_staged_edits(after.clone()));
            let mut staging = owner.state.borrow_mut();
            staging.number_shortcuts = state.number_shortcuts.clone();
            if reads_values(change)
                && let Some(error) = staging.session_mut().dispatch(calc_host::SkinIntent::Recalculate).error
            {
                return Err(refusal(error));
            }
            let stamp = staging.stamp();
            (member.workbook, member.base) = (Some(stamp.workbook), Some(stamp.model));
            let copied = layer.map(|layer| CopiedCells { workbook: stamp.workbook, ..layer });
            prepare_one(&mut staging, &member, copied.as_ref(), true)?
        };
        match next.change {
            PreparedChange::Edits(planned) => edits.extend(planned),
            PreparedChange::Paste(_, moved) => moves.push(moved),
            PreparedChange::Moves(_) => unreachable!("one sheet's plan"),
        }
        shown_from.extend(next.shown_from);
        written.extend(next.preview.writes.iter().map(|write| write.at));
        preview.properties.extend(next.preview.properties);
        for warning in next.preview.warnings {
            if !preview.warnings.contains(&warning) {
                preview.warnings.push(warning);
            }
        }
        after = next.after;
    }
    preview.writes = crate::proposal::write_diffs(&before, &after, written.into_iter().filter_map(Key::cell));
    let change = if moves.is_empty() { PreparedChange::Edits(edits) } else { PreparedChange::Moves(moves) };
    Ok(Prepared { change, preview, after, show: None, selection: None, copied: None, unconfirmed: false, pasted: None, shown_from })
}

/// The rectangle that holds `area` and `at`.
fn around(area: GridArea, at: CellKey) -> Option<GridArea> {
    let (first, last) = (area.first(), area.last());
    let first = CellKey::new(first.sheet(), first.row().min(at.row()), first.column().min(at.column())).ok()?;
    let last = CellKey::new(at.sheet(), last.row().max(at.row()), last.column().max(at.column())).ok()?;
    GridArea::new(first, last).ok()
}

/// `part` after `command` moved cells: what a view stands on goes along.
fn carry_view_part(state: &State, part: &mut calc_doc_model::ViewPart, command: &calc_host::WorkbookCommand) {
    if let Some(next) = state.session().carried_view_part(part, command) {
        *part = next;
    }
}

/// `member`: one sheet's part of a group's change, whose shape [`prepare_grouped`] has checked.
fn prepare_one(
    state: &mut State,
    request: &Batch,
    copied: Option<&CopiedCells>,
    member: bool,
) -> Result<Prepared, Refusal> {
    let base = state.stamp();
    state.check_base(request)?;
    if request
        .selection_seq
        .is_some_and(|seq| seq != state.selection_seq)
    {
        return Err(Refusal::StaleSelection);
    }
    let before = state.session().host().model().clone();
    let mut part = (**before.view_part()).clone();
    let mut edits = Vec::new();
    let mut areas = Vec::new();
    let mut ranges_with_metadata = Vec::new();
    let mut filter_sheets = BTreeSet::new();
    let mut pivot_cache = None;
    let mut inserted = None;
    let mut show = None;
    let mut selection = None;
    let mut sheet_copy = None;
    let mut unconfirmed = false;
    // The person already said yes to losing the worksheet, and with it to the names that go in the same step.
    let agreed = request.changes.iter()
        .any(|change| matches!(change, Change::Model(ModelChange::DeleteSheet { confirmed: true, .. })));
    let mut presentation = Vec::new();
    let mut warnings = Vec::new();
    let mut paste_plan = None;
    let mut pasted: Option<GridArea> = None;
    let mut shown_from = Vec::new();
    let mut checked_copy = false;
    let mut names = Vec::new();
    let mut scenario_changes = Vec::new();
    // Whether the ranges the request clears have checkboxes, whose edits are then in `edits`.
    let mut checkboxes = None;
    let mut structure = None;
    let mut page_setup = None;
    // What a person typed (Enter, Enter Selection, a page's input), for the formats Excel gives the cells.
    let mut typed = Vec::new();
    let row_above = if request.changes.len() > 1 && new_row_filled(request) {
        RowAbove::of(request, state.session().host())
    } else {
        None
    };
    // Several entries of one batch are judged together, once the workbook with all of them stands.
    let together = row_above.is_some() || request.changes.iter().filter(|change| matches!(change, Change::Model(
        ModelChange::Enter { .. } | ModelChange::EnterLiteral { .. } | ModelChange::EnterBound { .. } | ModelChange::ShowScenario { .. }))).count() > 1;
    let mut judged = BTreeSet::new();
    let mut styled = BTreeMap::new();
    let removes_anchor = request.changes.iter().any(|change| {
        matches!(change, Change::Presentation(PresentationChange::RemoveAnchor { .. }))
    });
    for change in &request.changes {
        match change {
            Change::Model(change) => match change {
                ModelChange::MoveSpillCell { .. } | ModelChange::MoveRange { .. }
                | ModelChange::CopyRange { .. } | ModelChange::CopyRangeContents { .. } => {
                    if matches!(change, ModelChange::MoveSpillCell { expected, .. } if *expected != base) {
                        return Err(invalid("The spill changed. Review the move again."));
                    }
                    require_current_model(request, base.model)?;
                    let cutting = matches!(change, ModelChange::MoveSpillCell { .. } | ModelChange::MoveRange { .. });
                    if request.changes.len() != 1 {
                        let message = if cutting {
                            "Submit the cell move as a single workbook change"
                        } else {
                            "Submit the cell copy as a single workbook change"
                        };
                        return Err(invalid(message));
                    }
                    let (source, paste, cell_move, occupied, alert) = match change {
                        ModelChange::MoveSpillCell { anchor, from, to, .. } => {
                            let (moving, paste) = plan_spill_move(state, *anchor, *from, *to)?;
                            (moving, paste, Some((*from, *to)), 0, false)
                        }
                        ModelChange::MoveRange { from, to, alert_before_overwriting }
                        | ModelChange::CopyRange { from, to, alert_before_overwriting } => {
                            let (source, paste, occupied) = plan_range_transfer(state, *from, *to, cutting, None)?;
                            (source, paste, None, occupied, *alert_before_overwriting)
                        }
                        ModelChange::CopyRangeContents { from, to, contents, alert_before_overwriting } => {
                            let (source, paste, occupied) = plan_range_transfer(state, *from, *to, false, Some(*contents))?;
                            (source, paste, None, occupied, *alert_before_overwriting)
                        }
                        _ => unreachable!("only paste changes enter this arm"),
                    };
                    if alert && occupied > 0 {
                        let noun = if occupied == 1 { "cell" } else { "cells" };
                        warnings.push(format!("Replace {occupied} occupied destination {noun}?"));
                    }
                    let held = state.session(); let host = held.host();
                    let target = paste.target();
                    pasted = Some(target);
                    let prepared = paste
                        .clone()
                        .into_edits(host)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    areas.push(target);
                    if cutting {
                        areas.push(source);
                        ranges_with_metadata.push(source);
                    }
                    areas.extend(prepared.iter().filter_map(|edit| match edit {
                        CellEdit::Set { at, .. } => Some(GridArea::cell(*at)),
                        CellEdit::SetArray { array, .. } => Some(array.area()),
                        _ => None,
                    }));
                    ranges_with_metadata.push(target);
                    edits.extend(prepared);
                    paste_plan = Some((paste, cutting, cell_move));
                }
                ModelChange::InsertRange { from, to, shift, copy } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Insert the range as one workbook change"));
                    }
                    let down = match shift {
                        InsertShift::Down => true,
                        InsertShift::Right => false,
                        _ => return Err(invalid("Shift cells down or right to insert a range")),
                    };
                    let paste = state.session_mut().prepare_range_insert(grid_area(*from)?, grid_area(*to)?, down, *copy)
                        .map_err(refusal)?;
                    let prepared = paste.clone().into_edits(state.session().host()).map_err(|reason| Refusal::Excel { reason })?;
                    areas.extend(prepared.iter().filter_map(|edit| match edit {
                        CellEdit::Set { at, .. } => Some(GridArea::cell(*at)),
                        CellEdit::Clear { area } => Some(*area),
                        _ => None,
                    }));
                    ranges_with_metadata.extend(areas.iter().copied());
                    edits.extend(prepared);
                    paste_plan = Some((paste, !copy, None));
                }
                ModelChange::Name { scope, change } => {
                    require_current_model(request, base.model)?;
                    let (plan, prepared, used) = crate::names::prepare(state, scope.clone(), change, &request.changes)?;
                    if used && !agreed {
                        warnings.push("Other formulas read the name being removed.".into());
                    }
                    areas.extend(prepared.iter().filter_map(|edit| match edit {
                        CellEdit::Set { at, .. } => Some(GridArea::cell(*at)),
                        CellEdit::SetArray { array, .. } => Some(array.area()),
                        _ => None,
                    }));
                    edits.extend(prepared);
                    names.push(plan);
                }
                ModelChange::InsertWorksheet { name, sheet, hidden } => {
                    if !edits.is_empty() || inserted.is_some() {
                        return Err(invalid("Insert the worksheet before entering its cells"));
                    }
                    if request.base != Some(base.model) {
                        return Err(Refusal::Conflict {
                            base: request.base.unwrap_or(base.model),
                            conflicts: vec![Target::Source(SourceRef::Workbook)],
                            diffs: Vec::new(),
                        });
                    }
                    let (id, edit) = state.session().prepare_worksheet_insert(name.clone()).map_err(refusal)?;
                    if Sheet::of(id) != *sheet {
                        return Err(invalid("The worksheet location changed. Request a fresh placement."));
                    }
                    inserted = Some((*sheet, name.clone()));
                    edits.push(edit);
                    if *hidden {
                        edits.push(CellEdit::Sheet(calc_doc_model::SheetEdit::SetVisibility {
                            sheet: id,
                            visibility: calc_doc_model::SheetVisibility::Hidden,
                        }));
                    }
                }
                ModelChange::InsertWorksheetBefore { .. } | ModelChange::InsertWorksheetAfter { .. } => {
                    if !edits.is_empty() || inserted.is_some() {
                        return Err(invalid("Insert the worksheet before entering its cells"));
                    }
                    require_current_model(request, base.model)?;
                    let before = match change {
                        ModelChange::InsertWorksheetBefore { before } => {
                            Some(crate::query::checked_sheet(state.session().host(), *before)?)
                        }
                        ModelChange::InsertWorksheetAfter { after } => {
                            let after = crate::query::checked_sheet(state.session().host(), *after)?;
                            let session = state.session();
                            let model = session.host().model();
                            let next = model.sheets().iter().skip_while(|entry| entry.id() != after).nth(1).map(|entry| entry.id());
                            next
                        }
                        _ => unreachable!("only worksheet inserts enter this arm"),
                    };
                    let name = state.session().next_default_sheet_name();
                    let (id, edit) = state.session().prepare_worksheet_insert_at(name.clone(), before).map_err(refusal)?;
                    inserted = Some((Sheet::of(id), name));
                    show = Some(id);
                    edits.push(edit);
                }
                ModelChange::CopySheet { sheet, before } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Copy one worksheet at a time."));
                    }
                    let session = state.session();
                    let sheet = tab_sheet(session.host(), *sheet)?;
                    let before = before
                        .map(|before| crate::query::checked_sheet(session.host(), before))
                        .transpose()?;
                    drop(session);
                    state.session_mut().keep_controls();
                    let session = state.session();
                    let copy = session.prepare_sheet_copy(sheet, before).map_err(|error| match error {
                        calc_host::SheetCopyRefusal::NotModelled { what, owner } => Refusal::NotModelled {
                            owner: owner.into(),
                            what: format!("Copying a sheet with {what}"),
                        },
                        calc_host::SheetCopyRefusal::Refused(reason) => Refusal::Excel { reason },
                    })?;
                    inserted = Some((Sheet::of(copy.sheet()), copy.name().to_owned()));
                    show = (!copy.hidden()).then(|| copy.sheet());
                    selection = Some(copy.selection().clone());
                    edits.extend_from_slice(copy.edits());
                    sheet_copy = Some(copy);
                }
                ModelChange::ShowPivotDetail { at, widths } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Show the details of a PivotTable value in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    allowed(held.host(), GridArea::cell(at), calc_host::ProtectedEdit::PivotDetail)?;
                    let detail = held.prepare_pivot_detail(at, calc_host::DetailSheet::Person, widths)
                        .map_err(detail_refusal)?;
                    inserted = Some((Sheet::of(detail.sheet), detail.name));
                    show = Some(detail.sheet);
                    selection = Some(detail.selection);
                    edits.extend(detail.edits);
                }
                ModelChange::SetTabColor { sheet, color } => {
                    require_current_model(request, base.model)?;
                    let session = state.session();
                    let sheet = tab_sheet(session.host(), *sheet)?;
                    let color = color.as_ref().map(crate::palette::style_color).transpose()?;
                    edits.extend(session.prepare_workbook_command(calc_host::WorkbookCommand::Sheet {
                        sheet: Some(sheet),
                        change: calc_host::SheetChange::SetTabColor(color),
                    }).map_err(refusal)?);
                }
                ModelChange::RenameSheet { sheet, name } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Rename one worksheet at a time."));
                    }
                    let session = state.session();
                    let sheet = tab_sheet(session.host(), *sheet)?;
                    edits.extend(session.prepare_workbook_command(calc_host::WorkbookCommand::Sheet {
                        sheet: Some(sheet),
                        change: calc_host::SheetChange::Rename { name: name.clone() },
                    }).map_err(refusal)?);
                }
                ModelChange::MoveSheet { sheet, position } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Move one worksheet at a time."));
                    }
                    let session = state.session();
                    let sheet = tab_sheet(session.host(), *sheet)?;
                    edits.extend(session.prepare_workbook_command(calc_host::WorkbookCommand::Sheet {
                        sheet: Some(sheet),
                        change: calc_host::SheetChange::Move { position: *position },
                    }).map_err(refusal)?);
                }
                ModelChange::DeleteSheet { sheet, .. } | ModelChange::SetSheetHidden { sheet, hidden: true } => {
                    require_current_model(request, base.model)?;
                    if !one_sheet(request) {
                        return Err(invalid("Delete or hide one worksheet at a time."));
                    }
                    let session = state.session();
                    let sheet = tab_sheet(session.host(), *sheet)?;
                    let model = session.host().model();
                    let visible = model.sheets().iter()
                        .filter(|entry| entry.visibility() == calc_doc_model::SheetVisibility::Visible)
                        .count();
                    let shown = model.sheet_by_id(sheet)
                        .is_some_and(|entry| entry.visibility() == calc_doc_model::SheetVisibility::Visible);
                    if shown && visible <= 1 {
                        return Err(Refusal::Excel {
                            reason: "A workbook must contain at least one visible worksheet.".into(),
                        });
                    }
                    let deleting = matches!(change, ModelChange::DeleteSheet { .. });
                    let chart = model.sheet_by_id(sheet).is_some_and(|tab| tab.kind() == calc_doc_model::SheetKind::Chart);
                    let dialog = session.host().loaded().sheet(sheet).is_some_and(|tab| tab.preserved_kind() == Some("dialog sheet"));
                    // A view may show blank cells of it, which are lost to the view all the same.
                    let read = model.view_part().anchors().any(|anchor| anchor.area().is_some_and(|area| area.sheet() == sheet));
                    if deleting && !agreed && (chart || dialog || read || session.host().used_area(sheet).is_some()) {
                        // Excel asks before it deletes a worksheet that holds a value and any chart sheet. A dialog
                        // sheet's contents are not shown here, so it asks too.
                        unconfirmed = true;
                        warnings.push("This sheet will be permanently deleted. Do you want to continue?".into());
                    }
                    let change = if deleting {
                        calc_host::SheetChange::Remove
                    } else {
                        calc_host::SheetChange::Hide
                    };
                    edits.extend(session.prepare_workbook_command(calc_host::WorkbookCommand::Sheet {
                        sheet: Some(sheet),
                        change,
                    }).map_err(refusal)?);
                }
                ModelChange::SetSheetHidden { sheet, hidden: false } => {
                    require_current_model(request, base.model)?;
                    if !one_sheet(request) {
                        return Err(invalid("Unhide one worksheet at a time."));
                    }
                    let session = state.session();
                    let sheet = tab_sheet(session.host(), *sheet)?;
                    edits.extend(session.prepare_workbook_command(calc_host::WorkbookCommand::Sheet {
                        sheet: Some(sheet),
                        change: calc_host::SheetChange::Show,
                    }).map_err(refusal)?);
                    show = Some(sheet);
                }
                ModelChange::ReviewCell { at, change } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Edit one note or comment at a time."));
                    }
                    let at = cell(*at)?;
                    allowed(state.session().host(), GridArea::cell(at), calc_host::ProtectedEdit::Objects)?;
                    let action = review_action(&before, at, change)?;
                    let command = calc_host::WorkbookCommand::ReviewAction {
                        at, revision: base.model.0, action,
                    };
                    let mut prepared = state.session().prepare_workbook_command(command).map_err(refusal)?;
                    if let calc_skin::ReviewChange::NewNote { shown: true, .. } = change {
                        for edit in &mut prepared {
                            if let calc_host::CellEdit::ReviewNotes { notes, .. } = edit {
                                notes.iter_mut().filter(|note| note.at == at && !note.compatibility).for_each(|note| note.shown = true);
                            }
                        }
                    }
                    edits.extend(prepared);
                    ranges_with_metadata.push(GridArea::cell(at));
                }
                ModelChange::SetCellHyperlink { at, target, display, tooltip } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Edit one worksheet hyperlink at a time."));
                    }
                    let at = cell(*at)?;
                    let prepared = crate::hyperlinks::prepare(
                        state, at, target, display.as_deref(), tooltip.as_deref(),
                    )?;
                    let area = GridArea::cell(at);
                    areas.push(area);
                    ranges_with_metadata.push(area);
                    edits.extend(prepared);
                }
                ModelChange::ToggleLinkedCheckbox { sheet, id } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Operate one worksheet checkbox at a time."));
                    }
                    let held = state.session(); let host = held.host();
                    let sheet = crate::query::checked_sheet(host, *sheet)?;
                    let control = host.form_controls(sheet).into_iter()
                        .find(|view| view.control.id == *id && view.control.kind == "CheckBox")
                        .ok_or_else(|| invalid("The worksheet checkbox is unavailable."))?;
                    if control.control.macro_name.is_some() {
                        return Err(Refusal::NotModelled {
                            owner: "dc-euei".into(), what: "Form control macro actions".into(),
                        });
                    }
                    let unsupported = |what: &str| Refusal::NotModelled {
                        owner: "dc-s2xup".into(), what: what.into(),
                    };
                    let at = control.link.ok_or_else(|| unsupported("Unlinked worksheet checkboxes"))?;
                    let Some(CoreRef::Logical(checked)) = control.linked.as_ref().map(|value| value.core_ref()) else {
                        return Err(unsupported("Linked worksheet checkbox values other than Booleans"));
                    };
                    rules(&state.session(), at)?;
                    edits.push(CellEdit::Set { at, input: CellInput::Logical(!checked) });
                    areas.push(GridArea::cell(at));
                }
                ModelChange::Enter { at, text, .. }
                | ModelChange::PasteText { at, text }
                | ModelChange::EnterStyled { at, text, .. }
                | ModelChange::RewriteFormula {
                    at, new_text: text, ..
                } => {
                    let at = cell(*at)?;
                    if !inserted.as_ref().is_some_and(|(sheet, _)| sheet.id() == at.sheet()) {
                        rules(&state.session(), at)?;
                    }
                    if let ModelChange::RewriteFormula { expected_old, .. } = change {
                        require_formula(
                            &before,
                            at,
                            expected_old,
                            text,
                            request.base.unwrap_or(base.model),
                        )?;
                    }
                    // A clipboard cell with the Text format keeps its characters: 00123 and =A1 are text.
                    let like = row_above.as_ref().and_then(|row| row.like(at));
                    let entry = match change {
                        ModelChange::Enter { .. } if like.is_some_and(|like| state.session().host().number_format(like) == Some("@"))
                            && !text.is_empty() && !text.starts_with('\'') =>
                        {
                            prepare_typed(&state.session(), at, &format!("'{text}"), together)?
                        }
                        ModelChange::EnterStyled { style, .. }
                            if style.number_format.as_deref() == Some("@") && !text.is_empty() =>
                        {
                            TypedEntry { route: EntryRoute::Pasted, ..prepare_typed(&state.session(), at, &format!("'{text}"), true)? }
                        }
                        ModelChange::EnterStyled { .. } | ModelChange::PasteText { .. } => {
                            state.session().prepare_pasted(at, text).map_err(|error| entry_refusal(at, error))?
                        }
                        ModelChange::Enter { over: true, .. } => {
                            let session = state.session();
                            prepare_typed(&session, at, &session.typed_over(like.unwrap_or(at), text), together)?
                        }
                        _ => prepare_typed(&state.session(), at, text, together)?,
                    };
                    if together && matches!(change, ModelChange::Enter { .. }) {
                        judged.insert(at);
                    }
                    if let ModelChange::EnterStyled { style, .. } = change {
                        require_current_model(request, base.model)?;
                        if state.session().host().sheet_contents_protected(at.sheet()) {
                            return Err(Refusal::Protected(source_area(GridArea::cell(at))));
                        }
                        if styled.insert(at, style.clone()).is_some() {
                            return Err(invalid("A clipboard cell has more than one style"));
                        }
                    }
                    if matches!(change, ModelChange::Enter { .. } | ModelChange::PasteText { .. } | ModelChange::EnterStyled { .. }) {
                        typed.push(entry.clone());
                    }
                    if matches!(change, ModelChange::PasteText { .. } | ModelChange::EnterStyled { .. }) {
                        pasted = pasted.map_or(Some(GridArea::cell(at)), |held| around(held, at));
                    }
                    edits.extend(entry.edits);
                    areas.push(GridArea::cell(at));
                }
                ModelChange::EnterSelection { at, areas: selected, .. }
                | ModelChange::EnterLiteral { at, areas: selected, .. } => {
                    let at = cell(*at)?;
                    let targets = selected.iter().copied().map(grid_area).collect::<Result<Vec<_>, _>>()?;
                    if targets.iter().any(|area| area.sheet() != at.sheet())
                        || !targets.iter().any(|area| area.contains(at))
                    {
                        return Err(invalid("The selection must contain the draft's cell on the same worksheet"));
                    }
                    let entries = match change {
                        ModelChange::EnterSelection { text, over, .. } => {
                            let session = state.session();
                            // The cell typed in decides for the whole selection.
                            let text = if *over { session.typed_over(at, text) } else { text.into() };
                            session.prepare_typed(at, &text, &targets).map(|entry| {
                                typed.push(entry.clone());
                                entry.edits
                            })
                        }
                        ModelChange::EnterLiteral { value, .. } if together && targets == [GridArea::cell(at)] => {
                            judged.insert(at);
                            state.session().prepare_literal_together(at, literal_input(value)?)
                        }
                        ModelChange::EnterLiteral { value, .. } => {
                            state.session().prepare_literal_entries(at, literal_input(value)?, &targets)
                        }
                        _ => unreachable!("the two entry variants"),
                    }.map_err(|error| {
                        match error {
                            IntentError::Validation(failure) => Refusal::Validation {
                                target: SourceRef::Cells { sheet: Sheet::of(at.sheet()), areas: selected.clone() },
                                reason: failure.to_string(),
                            },
                            other => refusal(other),
                        }
                    })?;
                    for entry in &entries {
                        let at = match entry {
                            CellEdit::Set { at, .. } => *at,
                            CellEdit::Clear { area } => area.first(),
                            _ => return Err(invalid("The selection entry produced an unsupported edit")),
                        };
                        if !inserted.as_ref().is_some_and(|(sheet, _)| sheet.id() == at.sheet()) {
                            rules(&state.session(), at)?;
                        }
                    }
                    edits.extend(entries);
                    areas.extend(targets);
                }
                ModelChange::EnterLegacyArray { area, text } => {
                    let area = grid_area(*area)?;
                    let entry = state.session().prepare_legacy_array(area, text).map_err(|error| {
                        match error {
                            IntentError::Validation(failure) => Refusal::Validation {
                                target: source_area(area),
                                reason: failure.to_string(),
                            },
                            other => refusal(other),
                        }
                    })?;
                    edits.push(entry);
                    areas.push(area);
                    ranges_with_metadata.push(area);
                }
                ModelChange::EnterBound { bound, text } => {
                    let at = match crate::query::bound_slot(state, bound)? {
                        crate::query::BoundSlot::Cell(at) => at,
                        crate::query::BoundSlot::Name { scope, name } => {
                            require_current_model(request, base.model)?;
                            let held = state.session();
                            let written = crate::names::facts(held.host(), &scope, &name)?.definition.formula;
                            let formula = crate::names::entered_formula(held.host(), &written, text);
                            drop(held);
                            // A page input changes a value somebody typed, never a formula.
                            if crate::names::constant_entry(&written).is_none() {
                                return Err(Refusal::Protected(SourceRef::Name { scope, name }));
                            }
                            let change = NameChange::SetFormula {
                                name, formula: formula?, comment: None,
                            };
                            let (plan, prepared, _) = crate::names::prepare(state, scope, &change, &request.changes)?;
                            edits.extend(prepared);
                            names.push(plan);
                            continue;
                        }
                    };
                    // The apostrophe of a list's choice keeps it a text; it is not the person's.
                    let mut entry = prepare_literal(&state.session(), at, text, together)?;
                    if together {
                        judged.insert(at);
                    }
                    if text.starts_with('\'') {
                        entry.route = EntryRoute::Pasted;
                    }
                    typed.push(entry.clone());
                    edits.extend(entry.edits);
                    areas.push(GridArea::cell(at));
                }
                ModelChange::ReplaceReference { at, expected_old, occurrence, with } => {
                    require_current_model(request, base.model)?;
                    let at = cell(*at)?;
                    rules(&state.session(), at)?;
                    require_formula(&before, at, expected_old, expected_old, request.base.unwrap_or(base.model))?;
                    let (text, target) = crate::references::replace(
                        state.session().host(), at, expected_old, *occurrence, with,
                    )?;
                    if target == at {
                        warnings.push("This edit would refer to its own formula cell.".into());
                    }
                    edits.extend(prepare_entry(&state.session(), at, &text)?);
                    areas.push(GridArea::cell(at));
                }
                ModelChange::IncrementBound { bound } => {
                    require_current_model(request, base.model)?;
                    let at = crate::query::bound_cell(state, bound)?;
                    literal_target(&state.session(), at)?;
                    let Some(CellInput::Number(count)) = before.cell(at) else {
                        return Err(invalid("The control needs a nonnegative integer"));
                    };
                    let count = count.get();
                    if count.fract() != 0.0 || !(0.0..999_999_999_999_999.0).contains(&count) {
                        return Err(invalid("The control needs an incrementable nonnegative integer"));
                    }
                    let next = (count as u64 + 1).to_string();
                    edits.extend(prepare_literal(&state.session(), at, &next, false)?.edits);
                    areas.push(GridArea::cell(at));
                }
                ModelChange::ShowScenario { scenario } => {
                    require_current_model(request, base.model)?;
                    let held = state.session();
                    let known: Vec<_> = crate::inventory::worksheet_scenarios(held.host(), scenario.sheet).collect();
                    let scenario = scenario_place(known.iter().map(|entry| entry.name.as_str()), &scenario.name)
                        .map(|place| &known[place])
                        .ok_or_else(|| invalid("The worksheet scenario is unavailable"))?;
                    for input in &scenario.inputs {
                        let text = String::from_utf16(input.value.utf16_code_units())
                            .map_err(|_| unavailable("dc-zh096", "This scenario’s input text"))?;
                        edits.extend(prepare_literal(&state.session(), input.at, &text, true)?.edits);
                        judged.insert(input.at);
                        areas.push(GridArea::cell(input.at));
                    }
                }
                ModelChange::SaveScenario { scenario, inputs } => {
                    require_current_model(request, base.model)?;
                    let change = save_scenario(state, scenario, ScenarioCells::Bindings(inputs), &mut edits)?;
                    scenario_changes.push(change);
                }
                ModelChange::SaveScenarioCells { scenario, areas } => {
                    require_current_model(request, base.model)?;
                    let change = save_scenario(state, scenario, ScenarioCells::Areas(areas), &mut edits)?;
                    scenario_changes.push(change);
                }
                ModelChange::SaveScenarioValues { scenario, values } => {
                    require_current_model(request, base.model)?;
                    let change = save_scenario(state, scenario, ScenarioCells::Values(values), &mut edits)?;
                    scenario_changes.push(change);
                }
                ModelChange::EditScenario { scenario, change } => {
                    require_current_model(request, base.model)?;
                    scenario_changes.extend(edit_scenario(state, scenario, change, &mut edits)?);
                }
                ModelChange::ResetInputs { inputs } => {
                    require_current_model(request, base.model)?;
                    let held = state.session(); let host = held.host();
                    let mut cells = Vec::new();
                    for bound in inputs {
                        let at = crate::query::bound_cell(state, bound)?;
                        if !cells.contains(&at) {
                            rules(&held, at)?;
                            cells.push(at);
                        }
                    }
                    for (at, edit) in calc_host::reset_inputs(host, &cells).map_err(invalid)? {
                        let input = match &edit {
                            CellEdit::Set { input, .. } => Some(input),
                            CellEdit::Clear { .. } => None,
                            _ => {
                                edits.push(edit);
                                continue;
                            }
                        };
                        let area = GridArea::cell(at);
                        if let Err(failure) = host.check_entry(at, input)
                            && failure.style == calc_host::ErrorStyle::Stop
                        {
                            return Err(Refusal::Validation {
                                target: source_area(area),
                                reason: failure.to_string(),
                            });
                        }
                        edits.push(edit);
                        areas.push(area);
                        ranges_with_metadata.push(area);
                    }
                }
                ModelChange::RewriteFormulaRun {
                    at,
                    expected_old,
                    new_text,
                    extent,
                } => {
                    let at = cell(*at)?;
                    let base = request.base.unwrap_or(base.model);
                    require_formula(&before, at, expected_old, new_text, base)?;
                    let (targets, replacements) = rewrite_run(state, at, *extent, new_text, base)?;
                    areas.extend(targets);
                    edits.extend(replacements);
                }
                ModelChange::ClearContents { areas: targets } => {
                    // Whether a checkbox of the selection is ticked decides for all its areas, on every worksheet.
                    if checkboxes.is_none() {
                        let cleared = request.changes.iter().filter_map(|change| match change {
                            Change::Model(ModelChange::ClearContents { areas }) => Some(areas),
                            _ => None,
                        });
                        let cleared = cleared.flatten().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
                        let prepared = calc_host::prepare_delete_checkboxes(state.session().host(), &cleared)
                            .map_err(|reason| Refusal::Excel { reason })?;
                        checkboxes = Some(prepared.is_some());
                        edits.extend(prepared.into_iter().flatten());
                    }
                    for target in targets {
                        let area = grid_area(*target)?;
                        editability(&state.session(), area, false)?;
                        if removes_anchor && warnings.is_empty() {
                            let held = state.session(); let host = held.host();
                            let reads = host.spill_area(area.first()).unwrap_or(area);
                            if host.dependency_readers(reads).any(|at| !area.contains(at)) {
                                warnings.push("Other formulas read the cells being cleared.".into());
                            }
                        }
                        if checkboxes != Some(true) {
                            edits.push(CellEdit::Clear { area });
                        }
                        ranges_with_metadata.extend((checkboxes == Some(true)).then_some(area));
                        areas.push(area);
                    }
                }
                ModelChange::PasteCopied { copy, to, contents } => {
                    // A single-cell destination can expand. Keep the preview's whole model
                    // revision so a concurrent edit outside the selected cell cannot be lost.
                    require_current_model(request, base.model)?;
                    let copied = copied
                        .filter(|copied| (copied.workbook, copied.id) == (base.workbook, *copy))
                        .ok_or_else(|| invalid("Copy worksheet cells again before pasting."))?;
                    if !checked_copy && !member {
                        check_paste_group(state, request, copied)?;
                        checked_copy = true;
                    }
                    let to = grid_area(*to)?;
                    let snapshot = match copied.snapshots.as_ref() {
                        [only] => only,
                        layers => {
                            let sheets = request.changes.iter().filter_map(grouped_sheet).collect::<Vec<_>>();
                            let at = sheets.iter().position(|sheet| *sheet == to.sheet()).expect("the target of this change");
                            calc_host::CopySnapshot::for_group(layers, state.session().host(), &sheets).map_err(|reason| Refusal::Excel { reason: reason.into() })?[at]
                        }
                    };
                    let plain = PasteCellOptions::default();
                    let (mode, transpose, options) = match contents {
                        PasteContents::Values => (Some(PasteMode::Values), false, plain),
                        PasteContents::Formulas => (Some(PasteMode::Formulas), false, plain),
                        PasteContents::AllTransposed => (Some(PasteMode::All), true, plain),
                        PasteContents::Link => (Some(PasteMode::Formulas), false, plain),
                        PasteContents::Special { part, transpose, skip_blanks, arithmetic } => {
                            let mode = match part {
                                PastePart::All | PastePart::AllUsingSourceTheme => Some(PasteMode::All),
                                PastePart::Formulas => Some(PasteMode::Formulas),
                                PastePart::Values => Some(PasteMode::Values),
                                PastePart::Formats | PastePart::Painted => Some(PasteMode::Formats),
                                PastePart::Comments => Some(PasteMode::Comments),
                                PastePart::Validation => Some(PasteMode::Validation),
                                PastePart::AllExceptBorders => Some(PasteMode::AllExceptBorders),
                                PastePart::FormulasAndNumberFormats => Some(PasteMode::FormulasAndNumberFormats),
                                PastePart::ValuesAndNumberFormats => Some(PasteMode::ValuesAndNumberFormats),
                                PastePart::AllMergingConditionalFormats => Some(PasteMode::AllMergingConditionalFormats),
                                PastePart::ColumnWidths => None,
                            };
                            let arithmetic = arithmetic.map(|operation| match operation {
                                PasteArithmetic::Add => HostPasteArithmetic::Add,
                                PasteArithmetic::Subtract => HostPasteArithmetic::Subtract,
                                PasteArithmetic::Multiply => HostPasteArithmetic::Multiply,
                                PasteArithmetic::Divide => HostPasteArithmetic::Divide,
                            });
                            (mode, *transpose, PasteCellOptions { skip_blanks: *skip_blanks, arithmetic })
                        }
                    };
                    let held = state.session(); let host = held.host();
                    let Some(mode) = mode else {
                        // Excel's Column Widths uses axis edits independently of cell options.
                        if host.sheet_contents_protected(to.sheet()) {
                            return Err(Refusal::Protected(SourceRef::Sheet(Sheet::of(to.sheet()))));
                        }
                        let (target, widths) = prepare_paste_column_widths(host, snapshot, to)
                            .map_err(|reason| Refusal::Excel { reason: reason.to_string() })?;
                        areas.push(target);
                        edits.extend(widths);
                        continue;
                    };
                    let Some(mode) = person_paste_mode(host, to, mode) else {
                        // Paste Formatting is offered, does nothing and leaves nothing to undo.
                        allowed(host, to, calc_host::ProtectedEdit::Cells(&[to]))?;
                        areas.push(to);
                        continue;
                    };
                    let excel = |reason| Refusal::Excel { reason };
                    let plan = if *contents == PasteContents::Link {
                        prepare_paste_oriented(host, PasteSource::Link(snapshot), to, mode, transpose)
                    } else if options == PasteCellOptions::default() {
                        host.prepare_range_transfer(snapshot, to, false, transpose, mode)
                    } else {
                        let source = PasteSource::Snapshot { snapshot, cut: false };
                        prepare_paste_oriented(host, source, to, mode, transpose)
                    }
                    .map_err(excel)?
                    .with_cell_options(host, options)
                    .map_err(|reason| match reason {
                        PasteOptionsRefusal::WorkbookChanged => invalid("The workbook changed after the preview; paste again."),
                        PasteOptionsRefusal::ProjectionUnavailable => invalid("The destination values are unavailable."),
                        PasteOptionsRefusal::NotModelled(what) => Refusal::NotModelled {
                            owner: "dc-oxh8w.43".into(),
                            what: format!("Paste Special operation {what}"),
                        },
                    })?;
                    let target = plan.target();
                    // Formats, notes, rules and widths alone fill no cell, so no table takes the cells in.
                    let fills = !matches!(contents, PasteContents::Special {
                        part: PastePart::Formats | PastePart::Painted | PastePart::Comments | PastePart::Validation | PastePart::ColumnWidths,
                        ..
                    });
                    pasted = fills.then_some(target);
                    areas.push(target);
                    if !ranges_with_metadata.contains(&target) {
                        ranges_with_metadata.push(target);
                    }
                    shown_from.extend(plan.shown_from());
                    let pasted = plan.into_edits(host).map_err(excel)?;
                    // Format Painter brings the source's lock too (docs/research/protection-2026-12-22).
                    let painted = matches!(contents, PasteContents::Special { part: PastePart::Painted, .. });
                    let keep = !painted && host.sheet_contents_protected(to.sheet());
                    edits.extend(if keep { calc_host::keep_locks(host, pasted) } else { pasted });
                }
                ModelChange::Watch { add, remove } => {
                    require_current_model(request, base.model)?;
                    let add = add.iter().copied().map(grid_area).collect::<Result<Vec<_>, _>>()?;
                    let remove = remove.iter().copied().map(cell).collect::<Result<Vec<_>, _>>()?;
                    let changed = calc_host::watches::change(state.session().host(), &add, &remove).map_err(|reason| Refusal::Excel { reason })?;
                    if changed.is_empty() {
                        return Err(invalid("The cells are watched already"));
                    }
                    ranges_with_metadata.extend(add.iter().copied().chain(remove.iter().copied().map(GridArea::cell)));
                    edits.extend(changed);
                }
                ModelChange::DataTable { area, row_input, column_input } => {
                    require_current_model(request, base.model)?;
                    let area = grid_area(*area)?;
                    let input = |at: &Option<Key>| at.map(cell).transpose();
                    let made = calc_host::prepare_data_table(state.session().host(), area, input(row_input)?, input(column_input)?)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    edits.extend(made);
                    areas.push(area);
                    ranges_with_metadata.push(area);
                }
                ModelChange::ApplyNames { areas: within, names, absolute_only } => {
                    require_current_model(request, base.model)?;
                    let within = within.iter().copied().map(grid_area).collect::<Result<Vec<_>, _>>()?;
                    if within.iter().any(|area| area.sheet() != within[0].sheet()) {
                        return Err(invalid("Select the cells of one worksheet to apply names to"));
                    }
                    let named = calc_host::prepare_apply_names(state.session().host(), &within, names, *absolute_only)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    areas.extend(named.iter().filter_map(|edit| match edit {
                        CellEdit::Set { at, .. } => Some(GridArea::cell(*at)),
                        CellEdit::SetArray { array, .. } => Some(array.area()),
                        _ => None,
                    }));
                    edits.extend(named);
                }
                ModelChange::FillAcross { areas: from, sheets, what } => {
                    require_current_model(request, base.model)?;
                    let from = from.iter().copied().map(grid_area).collect::<Result<Vec<_>, _>>()?;
                    let [first, rest @ ..] = from.as_slice() else { return Err(invalid("Select the cells to fill across")) };
                    if rest.iter().any(|area| area.sheet() != first.sheet()) {
                        return Err(invalid("Select the cells of one worksheet to fill across"));
                    }
                    let sheets: Vec<_> = sheets.iter().map(|sheet| sheet.id()).filter(|sheet| *sheet != first.sheet()).collect();
                    if sheets.is_empty() {
                        return Err(invalid("Select the worksheets to fill"));
                    }
                    let held = state.session();
                    let host = held.host();
                    if let Some(sheet) = sheets.iter().find(|sheet| host.sheet_contents_protected(**sheet)) {
                        return Err(Refusal::Protected(SourceRef::Sheet(Sheet::of(*sheet))));
                    }
                    edits.extend(calc_host::prepare_fill_across(host, &from, &sheets, *what).map_err(|reason| Refusal::Excel { reason })?);
                    let filled = sheets.iter().flat_map(|sheet| from.iter().map(|area| calc_host::across(*area, *sheet)));
                    areas.extend(filled.clone());
                    ranges_with_metadata.extend(filled);
                }
                ModelChange::FillRange { selected, direction } => {
                    require_current_model(request, base.model)?;
                    let selected = grid_area(*selected)?;
                    let first = selected.first();
                    let last = selected.last();
                    let (down, back) = match direction {
                        FillDirection::Down if first.row() < last.row() || selected.cell_count() == 1 && first.row() > 1 => (true, false),
                        FillDirection::Right if first.column() < last.column() || selected.cell_count() == 1 && first.column() > 1 => (false, false),
                        FillDirection::Up if first.row() < last.row() => (true, true),
                        FillDirection::Left if first.column() < last.column() => (false, true),
                        FillDirection::Down => return Err(invalid("Select at least two rows to fill down.")),
                        FillDirection::Right => return Err(invalid("Select at least two columns to fill right.")),
                        FillDirection::Up => return Err(invalid("Select at least two rows to fill up.")),
                        FillDirection::Left => return Err(invalid("Select at least two columns to fill left.")),
                    };
                    let held = state.session(); let host = held.host();
                    let excel = |reason| Refusal::Excel { reason };
                    let plan = calc_host::prepare_fill(host, selected, down, back).map_err(excel)?
                        .ok_or_else(|| invalid("No row or column comes before this one."))?;
                    pasted = Some(selected);
                    let target = plan.target();
                    areas.push(target);
                    if !ranges_with_metadata.contains(&target) {
                        ranges_with_metadata.push(target);
                    }
                    shown_from.extend(plan.shown_from());
                    edits.extend(plan.into_edits(host).map_err(excel)?);
                }
                ModelChange::ExtendFill { from, to, .. } | ModelChange::ExtendFillWithChoice { from, to, .. } => {
                    require_current_model(request, base.model)?;
                    let from = grid_area(*from)?;
                    let to = grid_area(*to)?;
                    let down = fill_axis(from, to)?;
                    let held = state.session(); let host = held.host();
                    let plan = match change {
                        ModelChange::ExtendFill {
                            invert_series,
                            lists,
                            ..
                        } => prepare_fill_handle(host, from, to, down, *invert_series, lists),
                        ModelChange::ExtendFillWithChoice { choice, lists, .. } => {
                            prepare_fill_handle_choice(host, from, to, down, *choice, lists)
                        }
                        _ => unreachable!("only Fill Handle commands enter this arm"),
                    }.map_err(|reason| Refusal::Excel { reason })?;
                    pasted = around(from, to.first()).and_then(|area| around(area, to.last()));
                    areas.push(to);
                    if !ranges_with_metadata.contains(&to) {
                        ranges_with_metadata.push(to);
                    }
                    shown_from.extend(plan.shown_from());
                    edits.extend(plan.into_edits(host).map_err(|reason| Refusal::Excel { reason })?);
                }
                ModelChange::FillSeries { selected, options, lists } => {
                    require_current_model(request, base.model)?;
                    let area = grid_area(*selected)?;
                    let unsupported = series_not_modelled;
                    if options.trend {
                        return Err(unsupported("Fill Series trend fitting"));
                    }
                    let step = match options.kind {
                        FillSeriesKind::Linear => SeriesStep::Linear(options.step),
                        FillSeriesKind::Growth => SeriesStep::Growth(options.step),
                        FillSeriesKind::Date(unit) => match unit {
                            SeriesDateUnit::Day => SeriesStep::Linear(options.step),
                            SeriesDateUnit::Weekday => SeriesStep::Weekdays(options.step),
                            SeriesDateUnit::Month => SeriesStep::Months(options.step),
                            SeriesDateUnit::Year => SeriesStep::Months(options.step * 12.0),
                        },
                        FillSeriesKind::AutoFill => {
                            let held = state.session(); let host = held.host();
                            if let Some(plan) = selected_autofill(host, area, options.in_columns, lists)? {
                                let target = plan.target();
                                areas.push(target);
                                if !ranges_with_metadata.contains(&target) {
                                    ranges_with_metadata.push(target);
                                }
                                edits.extend(plan.into_edits(host).map_err(|reason| Refusal::Excel { reason })?);
                            }
                            continue;
                        }
                    };
                    let span = if options.in_columns { area.row_count() } else { area.column_count() };
                    if span == 1 && options.stop.is_some() {
                        return Err(unsupported("Fill Series from a single starting cell to a stop value"));
                    }
                    let planned = prepare_numeric_series(state.session().host(), area, options.in_columns, step, options.stop)
                        .map_err(|error| match error {
                            SeriesRefusal::Destination(reason) => Refusal::Excel { reason: reason.to_string() },
                            SeriesRefusal::StartingValue => invalid("Enter a numeric starting value for the series."),
                            SeriesRefusal::CalculatedSeed => unsupported("Fill Series from a formula result"),
                            SeriesRefusal::NonFinite => unsupported("Fill Series results outside Excel's numeric range"),
                            SeriesRefusal::OscillatingStop => unsupported("Fill Series with a negative growth factor and a stop value"),
                            SeriesRefusal::DateSeed(what) => unsupported(&format!("Fill Series date steps from {what}")),
                        })?;
                    if !planned.is_empty() {
                        areas.push(area);
                        edits.extend(planned);
                    }
                }
                ModelChange::FlashFill { selected } => {
                    require_current_model(request, base.model)?;
                    let held = state.session(); let host = held.host();
                    let excel = |reason| Refusal::Excel { reason };
                    let plan = prepare_paste(host, PasteSource::FlashFill, grid_area(*selected)?, PasteMode::Values)
                        .map_err(excel)?;
                    areas.push(plan.target());
                    edits.extend(plan.into_edits(host).map_err(excel)?);
                }
                ModelChange::SetColumnsHidden { sheet, bands, hidden }
                | ModelChange::SetRowsHidden { sheet, bands, hidden } => {
                    require_current_model(request, base.model)?;
                    let held = state.session(); let host = held.host();
                    let visibility = if matches!(change, ModelChange::SetRowsHidden { .. }) {
                        prepare_row_visibility(host, sheet.id(), bands, *hidden)
                    } else {
                        prepare_column_visibility(host, sheet.id(), bands, *hidden)
                    };
                    edits.extend(visibility.map_err(|reason| Refusal::Excel { reason })?);
                }
                ModelChange::GroupBands { sheet, rows, first, last, group: add } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Group or ungroup as one workbook change"));
                    }
                    let (first, last) = (*first, *last);
                    let change = if *add {
                        calc_host::OutlineChange::Group { first, last }
                    } else {
                        calc_host::OutlineChange::Ungroup { first, last }
                    };
                    edits.extend(prepare_outline(state, *sheet, *rows, base.model, change)?);
                }
                ModelChange::OutlineDetail { sheet, rows, first, last, show } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Show or hide detail as one workbook change"));
                    }
                    let change = calc_host::OutlineChange::Detail { first: *first, last: *last, level: None, show: *show };
                    edits.extend(prepare_outline(state, *sheet, *rows, base.model, change)?);
                }
                ModelChange::ClearOutline { sheet } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Clear the outline as one workbook change"));
                    }
                    for rows in [true, false] {
                        edits.extend(prepare_outline(state, *sheet, rows, base.model, calc_host::OutlineChange::Clear)?);
                    }
                }
                ModelChange::AutoOutline { sheet, area } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Outline the worksheet as one workbook change"));
                    }
                    let id = crate::query::checked_sheet(state.session().host(), *sheet)?;
                    let within = area.map(grid_area).transpose()?.unwrap_or(GridArea::full_sheet(id));
                    if within.sheet() != id {
                        return Err(invalid("The cells to outline are on another worksheet"));
                    }
                    let mut grouped = false;
                    for rows in [true, false] {
                        let planned = prepare_outline(state, *sheet, rows, base.model, calc_host::OutlineChange::Auto(within))?;
                        grouped |= planned.iter().any(|edit| matches!(edit, CellEdit::AxisFormat(edit) if edit.format().outline_level() > 0));
                        edits.extend(planned);
                    }
                    if !grouped {
                        return Err(Refusal::Excel { reason: "Cannot create an outline.".into() });
                    }
                }
                ModelChange::OutlineSummary { sheet, below, right } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change the outline's settings as one workbook change"));
                    }
                    for (rows, after) in [(true, *below), (false, *right)] {
                        edits.extend(prepare_outline(state, *sheet, rows, base.model, calc_host::OutlineChange::SummaryAfter(after))?);
                    }
                }
                ModelChange::OutlineLevel { sheet, rows, level } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Show an outline level as one workbook change"));
                    }
                    edits.extend(prepare_outline(state, *sheet, *rows, base.model, calc_host::OutlineChange::ShowLevel(*level))?);
                }
                ModelChange::CreateTable { selected, headers, style, name } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Create a table as one workbook change"));
                    }
                    let held = state.session(); let host = held.host();
                    let selected = grid_area(*selected)?;
                    let area = if selected.cell_count() == 1 {
                        calc_host::current_region(host, selected.first())
                    } else {
                        selected
                    };
                    let taken = |name: &str| host.model().definitions().tables().iter().any(|table| {
                        table.name.eq_ignore_ascii_case(name) || table.display_name.eq_ignore_ascii_case(name)
                    });
                    let name = match name {
                        Some(name) => {
                            crate::tables::check_name(host, None, name)?;
                            name.clone()
                        }
                        None => (1..).map(|n| format!("Table{n}")).find(|name| !taken(name)).expect("an unused name"),
                    };
                    let revision = base.model.0;
                    let (area, change) = if *headers {
                        (area, calc_host::TableChange::Create { area, name })
                    } else {
                        // Excel inserts a header row above the range, shifting the range's columns down.
                        let top = GridArea::new(
                            area.first(),
                            CellKey::new(area.sheet(), area.first().row(), area.last().column())
                                .map_err(|_| invalid("The table does not fit on the worksheet"))?,
                        )
                        .expect("a row of the range");
                        let shift = calc_host::WorkbookCommand::ShiftCells { area: top, down: true, insert: true, from_after: false };
                        carry_view_part(state, &mut part, &shift);
                        let bare = state.session().without_filter_under(area).map_err(|reason| Refusal::Excel { reason })?;
                        let shift = match bare {
                            Some((without, bare)) => {
                                edits.extend(without);
                                bare.prepare_workbook_command(shift)
                            }
                            None => state.session().prepare_workbook_command(shift),
                        };
                        edits.extend(shift.map_err(refusal)?);
                        let bottom = CellKey::new(area.sheet(), area.last().row() + 1, area.last().column())
                            .map_err(|_| invalid("The table does not fit on the worksheet"))?;
                        let area = GridArea::new(area.first(), bottom).expect("a taller range");
                        (area, calc_host::TableChange::CreateInsertedHeaders { area, name })
                    };
                    let command = calc_host::WorkbookCommand::Table { revision, change };
                    let mut created = state.session().prepare_workbook_command(command).map_err(refusal)?;
                    // The shift for a header row has the cells' formats, and the table adds those of its columns.
                    let shifted = edits.iter_mut().find_map(|edit| match edit { CellEdit::Styles(styles) => Some(styles), _ => None });
                    let own = created.iter().position(|edit| matches!(edit, CellEdit::Styles(_)));
                    if let (Some(shifted), Some(own)) = (shifted, own) && let CellEdit::Styles(own) = created.remove(own) {
                        std::sync::Arc::make_mut(shifted).differential_formats = own.differential_formats.clone();
                    }
                    edits.extend(created);
                    if let Some(style) = style {
                        if !host.has_table_style(style) {
                            return Err(invalid("The workbook has no such table style."));
                        }
                        for edit in &mut edits {
                            if let CellEdit::Tables(tables) = edit && let Some(table) = tables.last_mut() {
                                table.style.name = Some(style.clone());
                            }
                        }
                    }
                    filter_sheets.insert(area.sheet());
                }
                ModelChange::StyleTable { at, style } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change a table's style as one workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session(); let host = held.host();
                    let table = host.model().definitions().tables().iter().find(|table| table.area.contains(at))
                        .ok_or_else(|| Refusal::Excel { reason: "Select a cell of a table.".into() })?;
                    let look = table.style.clone();
                    let change = calc_host::TableChange::Options {
                        part: table.part.clone(),
                        headers: table.header_rows > 0,
                        totals: table.totals_rows > 0,
                        style: style.clone(),
                        row_stripes: look.row_stripes,
                        column_stripes: look.column_stripes,
                        first_column: look.first_column,
                        last_column: look.last_column,
                    };
                    let command = calc_host::WorkbookCommand::Table { revision: base.model.0, change };
                    edits.extend(state.session().prepare_workbook_command(command).map_err(refusal)?);
                    filter_sheets.insert(at.sheet());
                }
                ModelChange::ChangeTable { at, change } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 && !new_row_filled(request) {
                        return Err(invalid("Change a table as one workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session(); let host = held.host();
                    edits.extend(crate::tables::prepare(&held, host, at, change)?);
                    filter_sheets.insert(at.sheet());
                }
                ModelChange::ShiftTable { selected, shift } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 && !new_row_filled(request) {
                        return Err(invalid("Insert or delete table rows or columns as one workbook change"));
                    }
                    let first = grid_area(*selected)?.first();
                    let held = state.session(); let host = held.host();
                    let table = host.model().definitions().tables().iter().find(|table| table.area.contains(first));
                    let cells = table.and_then(|table| shift.cells(*selected, &crate::query::table_bounds(table)))
                        .ok_or_else(|| Refusal::Excel { reason: "Select data rows or columns of one table.".into() })?;
                    let (cells, of) = (grid_area(cells)?, table.expect("a table").part.clone());
                    let change = match (shift.rows(), shift.inserts()) {
                        (true, insert) => calc_host::TableChange::ShiftRow { part: of, cells, insert },
                        (false, true) => calc_host::TableChange::InsertColumn { part: of, cells },
                        (false, false) => calc_host::TableChange::DeleteColumn { part: of, cells },
                    };
                    let command = calc_host::WorkbookCommand::Table { revision: base.model.0, change };
                    carry_view_part(state, &mut part, &command);
                    edits.extend(held.prepare_workbook_command(command).map_err(refusal)?);
                    let end = if shift.rows() {
                        CellKey::new(cells.sheet(), calc_host::value::MAX_ROWS, cells.last().column())
                    } else {
                        CellKey::new(cells.sheet(), cells.last().row(), calc_host::value::MAX_COLUMNS)
                    };
                    let tail = end.ok().and_then(|end| GridArea::new(cells.first(), end).ok())
                        .ok_or_else(|| invalid("Invalid worksheet area"))?;
                    areas.push(tail);
                    ranges_with_metadata.push(tail);
                    filter_sheets.insert(cells.sheet());
                }
                ModelChange::ChangeChart { sheet, name, change } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change a chart as one workbook change"));
                    }
                    let id = crate::query::checked_sheet(state.session().host(), *sheet)?;
                    let change = crate::chart_design::change(change)?;
                    edits.extend(state.session().prepare_chart_design(id, name, &change)
                        .map_err(|reason| Refusal::Excel { reason })?);
                }
                ModelChange::DeleteObjects { sheet, .. } | ModelChange::PlaceObjects { sheet, .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change worksheet objects as one workbook change"));
                    }
                    let id = crate::query::checked_sheet(state.session().host(), *sheet)?;
                    let change = match change {
                        ModelChange::PlaceObjects { places, .. } => calc_host::ObjectsChange::Place(
                            places.iter().map(|(name, frame)| Ok((name.clone(), crate::objects::points(state.session().host(), id, frame)?)))
                                .collect::<Result<_, Refusal>>()?),
                        ModelChange::DeleteObjects { names, .. } => calc_host::ObjectsChange::Delete(names.clone()),
                        _ => unreachable!("one of the two"),
                    };
                    edits.extend(state.session().prepare_objects(id, &change)
                        .map_err(|reason| Refusal::Excel { reason })?);
                }
                ModelChange::InsertSlicers { at, columns, corner } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Insert slicers as one workbook change"));
                    }
                    edits.extend(state.session().prepare_new_slicers(cell(*at)?, columns, cell(*corner)?)
                        .map_err(|reason| Refusal::Excel { reason })?);
                }
                ModelChange::ChooseSlicerItems { sheet, slicer, .. } | ModelChange::ConnectSlicer { sheet, slicer, .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Use a slicer in one workbook change"));
                    }
                    let held = state.session();
                    let id = crate::query::checked_sheet(held.host(), *sheet)?;
                    let cache = held.host().shapes(id).iter().find(|shape| shape.id == *slicer).and_then(|shape| shape.slicer.as_ref())
                        .map(|slicer| slicer.cache.clone()).ok_or_else(|| invalid("The slicer no longer exists"))?;
                    let changed = match change {
                        ModelChange::ChooseSlicerItems { items, .. } => calc_host::prepare_slicer_choice(held.host(), &cache, items),
                        ModelChange::ConnectSlicer { pivots, .. } => {
                            let parts = pivots.iter().map(|at| calc_host::pivot_part_at(held.host(), cell(*at)?).ok_or_else(|| invalid("The PivotTable no longer exists")))
                                .collect::<Result<Vec<_>, Refusal>>()?;
                            held.prepare_slicer_connections(&cache, &parts)
                        }
                        _ => unreachable!("one of the two"),
                    };
                    edits.extend(changed.map_err(|reason| Refusal::Excel { reason })?);
                    // A table that is connected or let go may show the same cells.
                    let shared = held.host().shapes(id).iter().find(|shape| shape.id == *slicer).and_then(|shape| shape.slicer.as_ref()?.pivot.as_ref())
                        .and_then(|slicer| calc_host::pivots_for_slicer(held.host(), slicer).next());
                    pivot_cache = shared.map(|table| table.cache_id);
                }
                ModelChange::InsertDrawing { sheet, drawing, frame } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Insert an object as one workbook change"));
                    }
                    let id = crate::query::checked_sheet(state.session().host(), *sheet)?;
                    let place = crate::objects::points(state.session().host(), id, frame)?;
                    let object = crate::drawing_edit::object(drawing)?;
                    edits.extend(state.session().prepare_new_object(id, &object, place)
                        .map_err(|reason| Refusal::Excel { reason })?);
                }
                ModelChange::PasteObjects { copy, sheet, at } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Paste objects as one workbook change"));
                    }
                    let id = crate::query::checked_sheet(state.session().host(), *sheet)?;
                    let at = at.map(cell).transpose()?;
                    let held = state.copied_objects.as_ref().filter(|(_, held, _)| held == copy);
                    let (.., objects) = held.ok_or_else(|| invalid("Copy the objects again before pasting."))?;
                    edits.extend(state.session().prepare_paste_objects(objects, id, at).map_err(|reason| Refusal::Excel { reason })?);
                }
                ModelChange::DuplicateObjects { sheet, names } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Duplicate objects as one workbook change"));
                    }
                    let id = crate::query::checked_sheet(state.session().host(), *sheet)?;
                    let session = state.session();
                    edits.extend(session.copy_objects(id, names).and_then(|copy| session.prepare_paste_objects(&copy, id, None))
                        .map_err(|reason| Refusal::Excel { reason })?);
                }
                ModelChange::MoveChart { sheet, name, to } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Move a chart as one workbook change"));
                    }
                    let id = crate::query::checked_sheet(state.session().host(), *sheet)?;
                    let to = match to {
                        calc_skin::ChartDestination::NewSheet(name) => calc_host::ChartDestination::NewSheet(name.clone()),
                        calc_skin::ChartDestination::Object(to) => {
                            calc_host::ChartDestination::Object(crate::query::checked_sheet(state.session().host(), *to)?)
                        }
                    };
                    let (on, planned) = state.session().prepare_move_chart(id, name, &to).map_err(|reason| Refusal::Excel { reason })?;
                    if let calc_host::ChartDestination::NewSheet(name) = to
                        && on != id
                    {
                        inserted = Some((Sheet::of(on), name));
                    }
                    show = (on != id).then_some(on);
                    edits.extend(planned);
                }
                ModelChange::ChangeDrawings { sheet, names, change } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change worksheet objects as one workbook change"));
                    }
                    let id = crate::query::checked_sheet(state.session().host(), *sheet)?;
                    let change = crate::drawing_edit::change(change)?;
                    edits.extend(state.session().prepare_drawing_change(id, names, &change)
                        .map_err(|reason| Refusal::Excel { reason })?);
                }
                ModelChange::InsertChartSheet { selected, chart } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Insert a chart as one workbook change"));
                    }
                    let selected = grid_area(*selected)?;
                    crate::query::checked_sheet(state.session().host(), Sheet::of(selected.sheet()))?;
                    let (id, name, planned) = state.session()
                        .prepare_new_chart_sheet(selected, &crate::chart_design::kind_name(*chart))
                        .map_err(|reason| Refusal::Excel { reason })?;
                    inserted = Some((Sheet::of(id), name));
                    show = Some(id);
                    edits.extend(planned);
                }
                ModelChange::InsertChart { selected, chart, shown, by_rows } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Insert a chart as one workbook change"));
                    }
                    let (selected, shown) = (grid_area(*selected)?, grid_area(*shown)?);
                    if selected.sheet() != shown.sheet() {
                        return Err(invalid("The chart's data and its place are on one worksheet"));
                    }
                    let kind = crate::chart_design::kind_name(*chart);
                    let prepared = state.session().prepare_new_chart(selected, &kind, shown, *by_rows)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    edits.extend(prepared);
                    areas.push(selected);
                }
                ModelChange::GoalSeek { target, goal, changing, found } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Seek a goal as one workbook change"));
                    }
                    let (target, changing) = (cell(*target)?, cell(*changing)?);
                    rules(&state.session(), changing)?;
                    let prepared = match found {
                        Some(RawValue::Number { bits }) => state.session().prepare_found(target, goal, changing, f64::from_bits(*bits)),
                        Some(_) => Err("Cell must contain a value.".into()),
                        None => state.session_mut().prepare_goal_seek(target, goal, changing).map(|(prepared, _)| prepared),
                    }.map_err(|reason| Refusal::Excel { reason })?;
                    edits.extend(prepared);
                    areas.push(GridArea::cell(changing));
                }
                ModelChange::SplitText { column, to, split, reads, replace } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Split text as one workbook change"));
                    }
                    let (column, to) = (grid_area(*column)?, cell(*to)?);
                    let session = state.session();
                    let fields = session.split_fields(column, to, split, reads, *replace)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    for calc_host::SplitField { at, text, as_text, as_date } in fields {
                        rules(&session, at)?;
                        let dated = if as_date { session.date_in_text_cell(at, &text) } else { None };
                        let entry = if let Some(entry) = dated {
                            styled.insert(at, calc_skin::clipboard::CellStyle { number_format: Some(calc_host::SHORT_DATE.into()), ..Default::default() });
                            entry
                        } else if as_text {
                            let style = calc_skin::clipboard::CellStyle { number_format: Some("@".into()), ..Default::default() };
                            styled.insert(at, style);
                            TypedEntry { route: EntryRoute::Pasted, ..prepare_typed(&session, at, &format!("'{text}"), true)? }
                        } else {
                            session.prepare_pasted(at, &text).map_err(|error| entry_refusal(at, error))?
                        };
                        typed.push(entry.clone());
                        edits.extend(entry.edits);
                        areas.push(GridArea::cell(at));
                    }
                }
                ModelChange::RemoveDuplicates { selected, columns, header } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Remove duplicates as one workbook change"));
                    }
                    let (prepared, found, from) = state.session()
                        .prepare_remove_duplicates(grid_area(*selected)?, columns, *header)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    if !prepared.is_empty() {
                        // A table's total row moves up too.
                        let last = found.area.last();
                        let end = CellKey::new(last.sheet(), calc_host::value::MAX_ROWS, last.column());
                        let changed = match (&found.table, end) {
                            (Some(_), Ok(end)) => GridArea::new(found.area.first(), end).expect("below the table"),
                            _ => found.area,
                        };
                        edits.extend(prepared);
                        shown_from.extend(from);
                        areas.push(changed);
                        ranges_with_metadata.push(changed);
                        filter_sheets.insert(changed.sheet());
                    }
                }
                ModelChange::Subtotal { selected, .. } | ModelChange::RemoveSubtotals { selected } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Add or remove subtotals as one workbook change"));
                    }
                    let selected = grid_area(*selected)?;
                    let prepared = match change {
                        ModelChange::Subtotal { by, function, columns, replace, page_breaks, below, .. } => {
                            state.session().prepare_subtotals(selected, &calc_host::Subtotals {
                                by: *by, function: *function, columns: columns.clone(), replace: *replace,
                                page_breaks: *page_breaks, below: *below,
                            })
                        }
                        _ => state.session().prepare_subtotals_removed(selected),
                    };
                    let prepared = prepared.map_err(|reason| Refusal::Excel { reason })?;
                    if !prepared.is_empty() {
                        edits.extend(prepared);
                        structure = Some(Sheet::of(selected.sheet()));
                    }
                }
                ModelChange::AdvancedFilter { list, criteria, to, unique } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Filter a list as one workbook change"));
                    }
                    let list = grid_area(*list)?;
                    let criteria = criteria.map(grid_area).transpose()?;
                    let to = to.map(grid_area).transpose()?;
                    let held = state.session();
                    may_filter(held.host(), list.first(), true)?;
                    let prepared = held.prepare_advanced_filter(list, criteria, to, *unique)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    areas.extend(prepared.iter().filter_map(|edit| match edit {
                        CellEdit::Set { at, .. } => Some(GridArea::cell(*at)),
                        CellEdit::Clear { area } => Some(*area),
                        _ => None,
                    }));
                    edits.extend(prepared);
                }
                ModelChange::InsertSparklines { data, cells, kind } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Insert sparklines as one workbook change"));
                    }
                    let (data, cells) = (grid_area(*data)?, grid_area(*cells)?);
                    let kind = crate::sparklines::kind_name(*kind);
                    let command = calc_host::WorkbookCommand::Sparkline {
                        sheet: cells.sheet(),
                        revision: base.model.0,
                        change: calc_host::SparklineChange::AddGroup { data, cells, kind },
                    };
                    edits.extend(state.session().prepare_workbook_command(command).map_err(refusal)?);
                    areas.push(cells);
                }
                ModelChange::EditSparklines { selected, active, change } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change sparklines as one workbook change"));
                    }
                    let selected = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
                    let active = grid_area(Area(*active, *active))?.first();
                    if selected.iter().any(|area| area.sheet() != active.sheet()) {
                        return Err(invalid("Select sparklines of one worksheet"));
                    }
                    let change = Box::new(crate::sparklines::edit(state.session().host(), active, change)?);
                    let command = calc_host::WorkbookCommand::Sparkline {
                        sheet: active.sheet(),
                        revision: base.model.0,
                        change: calc_host::SparklineChange::Selected { areas: selected.clone(), change },
                    };
                    edits.extend(state.session().prepare_workbook_command(command).map_err(refusal)?);
                    areas.extend(selected);
                }
                ModelChange::Consolidate { to, sources, function, top_labels, left_labels } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Consolidate as one workbook change"));
                    }
                    let to = cell(*to)?;
                    let mut ranges = Vec::new();
                    for text in sources {
                        let wrong = || Refusal::Excel { reason: format!("Consolidation reference is not valid: {text}") };
                        let source = SourceRef::parse(text, calc_skin::Notation::A1, &crate::query::address_book(state))
                            .map_err(|_| wrong())?;
                        ranges.extend(crate::query::source_areas(state, &source).map_err(|_| wrong())?);
                    }
                    let asked = calc_host::Consolidation {
                        function: *function, sources: ranges, top_labels: *top_labels, left_labels: *left_labels,
                    };
                    let session = state.session();
                    let prepared = session.prepare_consolidate(to, &asked).map_err(|reason| Refusal::Excel { reason })?;
                    for edit in &prepared {
                        if let CellEdit::Set { at, .. } = edit {
                            rules(&session, *at)?;
                            areas.push(GridArea::cell(*at));
                        }
                    }
                    edits.extend(prepared);
                }
                ModelChange::AddCellStyle { at, name, parts } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Add a cell style as one workbook change"));
                    }
                    let session = state.session();
                    let based_on = Some(session.host().cell_style(cell(*at)?));
                    let command = calc_host::WorkbookCommand::StyleTable {
                        change: calc_host::StyleChange::Add { name: name.clone(), based_on, parts: Some(*parts) },
                    };
                    edits.extend(session.prepare_workbook_command(command).map_err(refusal)?);
                    // No cell changes. The example stands for the style table in the preview.
                    ranges_with_metadata.push(GridArea::cell(cell(*at)?));
                }
                ModelChange::ApplyCellStyle { areas: selected, style } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Apply a cell style as one workbook change"));
                    }
                    let (prepared, touched) = crate::cell_format::apply_style(state, selected, style, request.selection_seq.is_some())?;
                    edits.extend(prepared);
                    areas.extend(touched.iter().copied());
                    ranges_with_metadata.extend(touched);
                }
                ModelChange::ToggleAutoFilter { selected } => {
                    require_current_model(request, base.model)?;
                    let selected = grid_area(*selected)?;
                    may_filter(state.session().host(), selected.first(), true)?;
                    edits.extend(prepare_filter_toggle(state.session().host(), selected)
                        .map_err(|reason| Refusal::Excel { reason })?);
                    filter_sheets.insert(selected.sheet());
                }
                ModelChange::ReapplyFilter { at } | ModelChange::ClearFilter { at } => {
                    require_current_model(request, base.model)?;
                    let at = cell(*at)?;
                    // The Data tab's Clear and Reapply stay grey even where "Use AutoFilter" is ticked (commands.tsv).
                    may_filter(state.session().host(), at, true)?;
                    let held = state.session(); let host = held.host();
                    let (filtered, from) = match change {
                        ModelChange::ClearFilter { .. } => calc_host::prepare_filter_clear(host, at).map(|edits| (edits, None)),
                        _ => calc_host::prepare_filter_reapply_from(host, at),
                    }.map_err(|reason| Refusal::Excel { reason })?;
                    edits.extend(filtered);
                    // Reapply sorts the rows again.
                    areas.extend(from.as_ref().map(calc_host::ShownFrom::target));
                    shown_from.extend(from);
                    filter_sheets.insert(at.sheet());
                }
                ModelChange::FilterByCell { at, by } => {
                    require_current_model(request, base.model)?;
                    let at = cell(*at)?;
                    let held = state.session();
                    let host = held.host();
                    may_filter(host, at, false)?;
                    edits.extend(
                        match by {
                            CellFilter::Value => calc_host::prepare_filter_by_cell(
                                host,
                                at,
                                calc_host::SelectedCellFilter::Value,
                            ),
                            CellFilter::Fill => calc_host::prepare_filter_by_cell(
                                host,
                                at,
                                calc_host::SelectedCellFilter::Fill,
                            ),
                            CellFilter::Font => calc_host::prepare_filter_by_cell(
                                host,
                                at,
                                calc_host::SelectedCellFilter::Font,
                            ),
                            CellFilter::Icon => calc_host::prepare_filter_by_icon(host, at),
                        }
                        .map_err(|reason| Refusal::Excel { reason })?,
                    );
                    filter_sheets.insert(at.sheet());
                }
                ModelChange::SetColumnFilter { at, values, blank, clear } => {
                    require_current_model(request, base.model)?;
                    let at = cell(*at)?;
                    may_filter(state.session().host(), at, false)?;
                    edits.extend(calc_host::prepare_filter_header(state.session().host(), at, values.clone(), *blank, *clear)
                        .map_err(|reason| Refusal::Excel { reason })?);
                    filter_sheets.insert(at.sheet());
                }
                ModelChange::FilterColumn { at, filter } => {
                    require_current_model(request, base.model)?;
                    let at = cell(*at)?;
                    let held = state.session();
                    let host = held.host();
                    may_filter(host, at, false)?;
                    let criteria = crate::column_filter::criteria(host, filter)?;
                    edits.extend(calc_host::prepare_filter_criteria(host, at, Some(criteria))
                        .map_err(|reason| Refusal::Excel { reason })?);
                    filter_sheets.insert(at.sheet());
                }
                ModelChange::SetValidation { selected, settings } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Apply Data Validation as one workbook change"));
                    }
                    let selected = grid_area(*selected)?;
                    if let Some(edit) = crate::validation::prepare(state.session().host(), selected, settings)? {
                        edits.push(edit);
                        areas.push(selected);
                        ranges_with_metadata.push(selected);
                    }
                }
                ModelChange::SetValidationRule { selected, rule } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Apply Data Validation as one workbook change"));
                    }
                    let selected = grid_area(*selected)?;
                    if let Some(edit) = crate::validation_rule::prepare(state.session().host(), selected, rule)? {
                        edits.push(edit);
                        areas.push(selected);
                        ranges_with_metadata.push(selected);
                    }
                }
                ModelChange::PageSetup { sheet, .. } | ModelChange::AddPrintArea { sheet, .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Apply Page Setup as one workbook change"));
                    }
                    let prepare = |settings| crate::page_setup::prepare(state, *sheet, settings, base.model);
                    let prepared = match change {
                        ModelChange::PageSetup { settings, .. } => prepare(settings),
                        ModelChange::AddPrintArea { areas, .. } => {
                            prepare(&crate::page_setup::add_print_area(state, *sheet, areas)?)
                        }
                        _ => unreachable!(),
                    }?;
                    if !prepared.is_empty() {
                        page_setup = Some(*sheet);
                    }
                    edits.extend(prepared);
                }
                ModelChange::AddConditionalRule { .. }
                | ModelChange::ArrangeConditionalRules { .. }
                | ModelChange::EditConditionalRule { .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Apply Conditional Formatting as one workbook change"));
                    }
                    let (prepared, touched) = match change {
                        ModelChange::AddConditionalRule { sheet, rule } => {
                            crate::conditional::prepare(state, *sheet, rule, base.model)?
                        }
                        ModelChange::ArrangeConditionalRules { sheet, order } => {
                            crate::conditional::arrange(state, *sheet, order, base.model)?
                        }
                        ModelChange::EditConditionalRule { sheet, edit } => {
                            crate::conditional::edit(state, *sheet, edit, base.model)?
                        }
                        _ => unreachable!(),
                    };
                    edits.extend(prepared);
                    areas.extend(touched.iter().copied());
                    ranges_with_metadata.extend(touched);
                }
                ModelChange::Replace { scope, options, replacement, only } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Replace as one workbook change"));
                    }
                    let (prepared, touched) = crate::find::replace(state, scope, options, replacement, *only, base.model)?;
                    // A new entry can bring its number format, which the page redraws.
                    if prepared.iter().any(|edit| matches!(edit, CellEdit::Styles(_))) {
                        ranges_with_metadata.extend(touched.iter().copied());
                    }
                    edits.extend(prepared);
                    areas.extend(touched);
                }
                ModelChange::SetAxisSize { sheet, rows, bands, size } => {
                    require_current_model(request, base.model)?;
                    let prepared = calc_host::prepare_axis_sizes(state.session().host(), sheet.id(), *rows, bands, *size)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    edits.extend(prepared);
                }
                ModelChange::Iteration(choice) => {
                    require_current_model(request, base.model)?;
                    let max_change = f64::from_bits(choice.max_change_bits);
                    if !(1..=32767).contains(&choice.max_iterations) || !max_change.is_finite() || max_change < 0.0 {
                        return Err(invalid("Maximum Iterations is 1 to 32767, and Maximum Change is 0 or more."));
                    }
                    edits.push(CellEdit::SetIteration(calc_host::IterationSettings::new(
                        choice.enabled, choice.max_iterations, max_change,
                    )));
                }
                ModelChange::DefaultColumnWidth { sheet, width } => {
                    require_current_model(request, base.model)?;
                    let prepared = calc_host::prepare_default_column_width(state.session().host(), sheet.id(), *width)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    edits.extend(prepared);
                }
                ModelChange::FitAxisSizes { .. } | ModelChange::FitPivotColumns { .. } => {
                    let (sheet, rows, sizes) = match change {
                        ModelChange::FitAxisSizes { sheet, rows, sizes } => (sheet, *rows, sizes),
                        ModelChange::FitPivotColumns { sheet, sizes } => (sheet, false, sizes),
                        _ => unreachable!("only fitted sizes enter this arm"),
                    };
                    require_current_model(request, base.model)?;
                    let command = calc_host::WorkbookCommand::FitContents {
                        sheet: sheet.id(),
                        rows,
                        revision: base.model.0,
                        sizes: sizes.iter().map(|&(band, size)| (band, size.to_bits())).collect(),
                    };
                    edits.extend(state.session().prepare_workbook_command(command).map_err(refusal)?);
                }
                ModelChange::InsertCells { selected, .. } | ModelChange::DeleteCells { selected, .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Insert or delete cells as one workbook change"));
                    }
                    let area = grid_area(*selected)?;
                    let (first, last) = (area.first(), area.last());
                    // (insert, rows or columns of the axis edit, shift down or up for a cell shift)
                    let (insert, axis, down) = match change {
                        ModelChange::InsertCells { shift, .. } => (true, match shift {
                            InsertShift::EntireRow => Some(Axis::Rows),
                            InsertShift::EntireColumn => Some(Axis::Columns),
                            InsertShift::Right | InsertShift::Down => None,
                        }, *shift == InsertShift::Down),
                        ModelChange::DeleteCells { shift, .. } => (false, match shift {
                            DeleteShift::EntireRow => Some(Axis::Rows),
                            DeleteShift::EntireColumn => Some(Axis::Columns),
                            DeleteShift::Left | DeleteShift::Up => None,
                        }, *shift == DeleteShift::Up),
                        _ => unreachable!("only insert and delete enter this arm"),
                    };
                    match axis {
                        Some(axis) => {
                            let (at, count) = match axis {
                                Axis::Rows => (first.row(), last.row() - first.row() + 1),
                                Axis::Columns => (first.column(), last.column() - first.column() + 1),
                            };
                            let kind = if insert { calc_host::AxisChange::Insert } else { calc_host::AxisChange::Delete };
                            let edit = calc_host::AxisEdit::new(area.sheet(), axis, kind, at, count)
                                .map_err(|error| Refusal::Excel { reason: error.to_string() })?;
                            if request.changes.len() != 1 || !edits.is_empty() {
                                return Err(invalid("Insert or delete rows and columns as one workbook change"));
                            }
                            edits.push(CellEdit::Axis(edit));
                            structure = Some(Sheet::of(area.sheet()));
                        }
                        None => {
                            let command = calc_host::WorkbookCommand::ShiftCells { area, down, insert, from_after: false };
                            carry_view_part(state, &mut part, &command);
                            edits.extend(state.session().prepare_workbook_command(command).map_err(refusal)?);
                            // Everything from the rectangle to the end of its rows or columns moves.
                            let end = if down {
                                CellKey::new(area.sheet(), calc_host::value::MAX_ROWS, last.column())
                            } else {
                                CellKey::new(area.sheet(), last.row(), calc_host::value::MAX_COLUMNS)
                            };
                            let tail = end.ok().and_then(|end| GridArea::new(first, end).ok())
                                .ok_or_else(|| invalid("Invalid worksheet area"))?;
                            areas.push(tail);
                            ranges_with_metadata.push(tail);
                        }
                    }
                }
                ModelChange::FormatCells { areas: selected, format } => {
                    require_current_model(request, base.model)?;
                    // A manual line break wraps only the cells this same batch enters.
                    let wraps_entry = **format == (CellFormatting { wrap: Some(true), ..Default::default() })
                        && match request.changes.as_slice() {
                            [Change::Model(ModelChange::Enter { at, .. }), _] => {
                                selected.as_slice() == [Area(*at, *at)]
                            }
                            [Change::Model(ModelChange::EnterSelection { areas, .. }), _] => selected == areas,
                            _ => false,
                        };
                    if request.changes.len() != 1 && !wraps_entry {
                        return Err(invalid("Apply Format Cells as one workbook change"));
                    }
                    let (prepared, touched) = crate::cell_format::prepare(state, selected, format, request.selection_seq.is_some())?;
                    edits.extend(prepared);
                    areas.extend(touched.iter().copied());
                    ranges_with_metadata.extend(touched);
                }
                ModelChange::StepIndent { areas: selected, more } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change the indent as one workbook change"));
                    }
                    let (prepared, touched) = crate::cell_format::step_indent(state, selected, *more, request.selection_seq.is_some())?;
                    edits.extend(prepared);
                    areas.extend(touched.iter().copied());
                    ranges_with_metadata.extend(touched);
                }
                ModelChange::Clear { areas: selected, what } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Clear cells as one workbook change"));
                    }
                    let (prepared, touched) = crate::cell_format::clear(state, selected, *what)?;
                    edits.extend(prepared);
                    areas.extend(touched.iter().copied());
                    ranges_with_metadata.extend(touched);
                }
                ModelChange::ShowAllNotes { shown } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Show or close all notes as one workbook change"));
                    }
                    let held = state.session(); let host = held.host();
                    let shown = calc_host::prepare_show_notes(host, *shown);
                    for edit in &shown {
                        if let calc_host::CellEdit::ReviewNotes { sheet, .. } = edit {
                            let notes = host.model().definitions().review_notes(*sheet);
                            ranges_with_metadata.extend(notes.iter().map(|note| GridArea::cell(note.at)));
                        }
                    }
                    edits.extend(shown);
                }
                ModelChange::ConvertNotes { sheet } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Convert notes as one workbook change"));
                    }
                    let held = state.session(); let host = held.host();
                    let sheet = crate::query::checked_sheet(host, *sheet)?;
                    allowed(host, GridArea::full_sheet(sheet), calc_host::ProtectedEdit::Objects)?;
                    edits.extend(calc_host::prepare_convert_notes(host, sheet).map_err(|reason| Refusal::Excel { reason })?);
                    let notes = host.model().definitions().review_notes(sheet);
                    ranges_with_metadata.extend(notes.iter().map(|note| GridArea::cell(note.at)));
                }
                ModelChange::Checkboxes { areas: selected, change } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change checkboxes as one workbook change"));
                    }
                    let selected = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
                    for &area in &selected {
                        editability(&state.session(), area, false)?;
                    }
                    let change = match change {
                        calc_skin::CheckboxChange::Insert => calc_host::CheckboxChange::Insert,
                        calc_skin::CheckboxChange::Tick => calc_host::CheckboxChange::Set(true),
                        calc_skin::CheckboxChange::Untick => calc_host::CheckboxChange::Set(false),
                    };
                    edits.extend(calc_host::prepare_checkboxes(state.session().host(), &selected, change)
                        .map_err(|reason| Refusal::Excel { reason })?);
                    areas.extend(selected.iter().copied());
                    ranges_with_metadata.extend(selected);
                }
                ModelChange::MergeAcross { areas: selected } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Merge Across as one workbook change"));
                    }
                    let selected = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
                    let command = calc_host::WorkbookCommand::MergeCells { areas: selected.clone(), across: true };
                    edits.extend(state.session().prepare_workbook_command(command).map_err(refusal)?);
                    areas.extend(selected.iter().copied());
                    ranges_with_metadata.extend(selected);
                }
                ModelChange::SetAllBorders { selected }
                | ModelChange::SetOutlineBorder { selected }
                | ModelChange::SetThickOutlineBorder { selected }
                | ModelChange::ClearBorders { selected }
                | ModelChange::SetHorizontalBorders { selected, .. }
                | ModelChange::SetSideBorder { selected, .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Apply borders as one workbook change"));
                    }
                    let selected = grid_area(*selected)?;
                    let held = state.session(); let host = held.host();
                    let affected = match change {
                        ModelChange::SetSideBorder { side, .. } => calc_host::border_affected_areas(selected, Some(*side)),
                        ModelChange::SetHorizontalBorders { top, .. } => {
                            let mut bands = calc_host::border_affected_areas(selected, Some(BorderSide::Bottom));
                            if *top {
                                for band in calc_host::border_affected_areas(selected, Some(BorderSide::Top)) {
                                    if !bands.contains(&band) {
                                        bands.push(band);
                                    }
                                }
                            }
                            bands
                        }
                        _ => calc_host::border_affected_areas(selected, None),
                    };
                    crate::cell_format::check_border_merges(host, selected, &affected, false, |_| {
                        !matches!(change, ModelChange::SetAllBorders { .. })
                    })?;
                    let excel = |reason| Refusal::Excel { reason };
                    let border_edits = match change {
                        ModelChange::SetAllBorders { .. } => calc_host::prepare_all_borders(host, selected),
                        ModelChange::SetOutlineBorder { .. } => calc_host::prepare_outline_border(host, selected),
                        ModelChange::SetThickOutlineBorder { .. } => {
                            calc_host::prepare_thick_outline_border(host, selected)
                        }
                        ModelChange::SetSideBorder { side, .. } => {
                            calc_host::prepare_side_border(host, selected, *side)
                        }
                        ModelChange::SetHorizontalBorders { top, bottom, .. } => {
                            calc_host::prepare_horizontal_borders(host, selected, *top, *bottom)
                        }
                        ModelChange::ClearBorders { .. } => {
                            for at in calc_host::format_samples(host, &affected).map_err(excel)? {
                                let border = calc_host::border_for_style(host.styles(), host.cell_style(at))
                                    .map_err(excel)?;
                                if border.is_some_and(|border| !border.other_children.is_empty()) {
                                    return Err(unavailable("dc-s2xup", "Removing unmodelled imported border fields"));
                                }
                            }
                            calc_host::prepare_no_borders(host, selected)
                        }
                        _ => unreachable!("only worksheet border commands enter this arm"),
                    };
                    edits.extend(border_edits.map_err(excel)?);
                    areas.extend(affected.iter().copied());
                    ranges_with_metadata.extend(affected);
                }
                ModelChange::RefreshPivot { at, expected } => {
                    require_current_model(request, base.model)?;
                    if expected.workbook != base.workbook || expected.calc != base.calc || expected.model != base.model {
                        return Err(invalid("The workbook or calculation changed. Review the PivotTable again."));
                    }
                    if request.changes.len() != 1 {
                        return Err(invalid("Refresh the PivotTable cache in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let table = before.definitions().pivots().tables().find(|table| table.area.contains(at))
                        .ok_or_else(|| invalid("Choose a cell inside the PivotTable"))?;
                    // Grey in Excel on a protected sheet, with Use PivotTable or without.
                    allowed(state.session().host(), table.area, calc_host::ProtectedEdit::Sheet)?;
                    edits.extend(state.session().prepare_pivot_refresh(at.sheet(), &table.part).map_err(refusal)?);
                    pivot_cache = Some(table.cache_id);
                }
                ModelChange::SortPivot { at, field, sort } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Sort the PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let host = held.host();
                    allowed(host, GridArea::cell(at), calc_host::ProtectedEdit::PivotFilter)?;
                    let sort = match *sort {
                        calc_skin::PivotSort::Manual => calc_host::PivotSort::Manual,
                        calc_skin::PivotSort::Sorted { descending, by } => calc_host::PivotSort::Sorted { descending, by },
                    };
                    if let Some(sorted) = calc_host::prepare_pivot_sort(host, at, *field as usize, sort)
                        .map_err(|reason| Refusal::Excel { reason })?
                    {
                        edits.extend(sorted);
                        areas.push(GridArea::cell(at));
                        pivot_cache = calc_host::pivot_cache_at(host, at);
                    }
                }
                ModelChange::SortPivotFrom { at, descending, across } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Sort the PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let host = held.host();
                    allowed(host, GridArea::cell(at), calc_host::ProtectedEdit::PivotFilter)?;
                    let sort = if *across { calc_host::prepare_pivot_sort_across } else { calc_host::prepare_pivot_sort_from };
                    if let Some(sorted) = sort(host, at, *descending)
                        .map_err(|reason| Refusal::Excel { reason })?
                    {
                        edits.extend(sorted);
                        areas.push(GridArea::cell(at));
                        pivot_cache = crate::pivot_facts::table_at(host, at).map(|table| table.cache_id);
                    }
                }
                ModelChange::ChangePivotItems { at, areas: chosen, change } => {
                    use calc_skin::{PivotItemEdit as Edit, PivotItemMove as Way};
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change the items of a PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let chosen = chosen.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
                    let held = state.session();
                    let host = held.host();
                    let (needed, change) = match *change {
                        Edit::Move(way) => (calc_host::ProtectedEdit::PivotFilter, calc_host::PivotItemEdit::Move(match way {
                            Way::Beginning => calc_host::PivotItemMove::Beginning,
                            Way::Back => calc_host::PivotItemMove::Back,
                            Way::Forward => calc_host::PivotItemMove::Forward,
                            Way::End => calc_host::PivotItemMove::End,
                        })),
                        Edit::Keep => (calc_host::ProtectedEdit::PivotFilter, calc_host::PivotItemEdit::Keep),
                        Edit::Hide => (calc_host::ProtectedEdit::PivotFilter, calc_host::PivotItemEdit::Hide),
                        Edit::ExpandField(expand) => (calc_host::ProtectedEdit::PivotDetail, calc_host::PivotItemEdit::ExpandField(expand)),
                        Edit::To(field) => (calc_host::ProtectedEdit::PivotDetail, calc_host::PivotItemEdit::To(field)),
                    };
                    allowed(host, GridArea::cell(at), needed)?;
                    if let Some(changed) = calc_host::prepare_pivot_items(host, at, &chosen, change).map_err(|reason| Refusal::Excel { reason })? {
                        edits.extend(changed);
                        areas.push(GridArea::cell(at));
                        pivot_cache = crate::pivot_facts::table_at(host, at).map(|table| table.cache_id);
                    }
                }
                ModelChange::GroupPivotItems { at, areas: chosen, edit } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Group the items of a PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let chosen = chosen.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
                    let held = state.session();
                    let host = held.host();
                    allowed(host, GridArea::cell(at), calc_host::ProtectedEdit::PivotFilter)?;
                    let grouped = crate::pivot_facts::grouped(host, at, &chosen, edit).map_err(|reason| Refusal::Excel { reason })?;
                    if !grouped.is_empty() {
                        edits.extend(grouped);
                        areas.push(GridArea::cell(at));
                        pivot_cache = crate::pivot_facts::table_at(host, at).map(|table| table.cache_id);
                    }
                }
                ModelChange::CalculatePivotFields { at, fields } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change the calculated fields of a PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let host = held.host();
                    let table = crate::pivot_facts::table_at(host, at).ok_or_else(|| invalid("Select a cell of a PivotTable"))?;
                    let fields: Vec<_> = fields.iter().map(|field| calc_host::PivotCalculatedField { name: field.name.clone(), formula: field.formula.clone() }).collect();
                    if !fields.is_empty() {
                        edits.extend(calc_host::prepare_pivot_calculated_fields(host, table, &fields).map_err(|reason| Refusal::Excel { reason })?);
                        areas.push(GridArea::cell(at));
                        pivot_cache = Some(table.cache_id);
                    }
                }
                ModelChange::CalculatePivotItems { at, .. } | ModelChange::OrderPivotFormulas { at, .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change the calculated items of a PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let host = held.host();
                    let table = crate::pivot_facts::table_at(host, at).ok_or_else(|| invalid("Select a cell of a PivotTable"))?;
                    let planned = match change {
                        ModelChange::CalculatePivotItems { field, items, .. } => {
                            let items: Vec<_> = items.iter().map(|item| calc_host::PivotCalculatedField { name: item.name.clone(), formula: item.formula.clone() }).collect();
                            calc_host::prepare_pivot_calculated_items(host, table, *field as usize, &items)
                        }
                        ModelChange::OrderPivotFormulas { order, .. } => calc_host::prepare_pivot_solve_order(host, table, order),
                        _ => unreachable!("matched above"),
                    };
                    edits.extend(planned.map_err(|reason| Refusal::Excel { reason })?);
                    areas.push(GridArea::cell(at));
                    pivot_cache = Some(table.cache_id);
                }
                ModelChange::ListPivotFormulas { at } | ModelChange::ShowPivotPage { at, .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Add one worksheet at a time."));
                    }
                    let at = cell(*at)?;
                    let session = state.session();
                    let plan = match change {
                        ModelChange::ShowPivotPage { field, item, .. } => {
                            let before = session.selection().active.map_or(at.sheet(), |active| active.sheet());
                            session.prepare_pivot_filter_page(at, *field, *item, before)
                        }
                        _ => session.prepare_pivot_formula_list(at, at.sheet()),
                    }.map_err(|reason| Refusal::Excel { reason })?;
                    inserted = Some((Sheet::of(plan.sheet), plan.name));
                    show = Some(plan.sheet);
                    selection = Some(calc_host::Selection { active: Some(plan.selected.first()), areas: vec![plan.selected] });
                    edits.extend(plan.edits);
                }
                ModelChange::InsertPivot { to, .. } | ModelChange::InsertPivotFrom { to, .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Insert the PivotTable in a single workbook change"));
                    }
                    // A new worksheet stands before the one with the records, or with a name before the one in front.
                    let (records, before) = match change {
                        ModelChange::InsertPivotFrom { source, at, .. } => {
                            let at = cell(*at)?;
                            (calc_host::PivotRecords::Named { text: source.clone(), at }, at.sheet())
                        }
                        ModelChange::InsertPivot { source, .. } => {
                            let source = grid_area(*source)?;
                            (source.into(), source.sheet())
                        }
                        _ => unreachable!("matched above"),
                    };
                    let Some(to) = to else {
                        let session = state.session();
                        let plan = session.prepare_pivot_on_new_sheet(records, before, &calc_host::PivotFields::default())
                            .map_err(invalid)?;
                        inserted = Some((Sheet::of(plan.sheet), plan.name));
                        show = Some(plan.sheet);
                        selection = Some(calc_host::Selection { active: Some(plan.selected.first()), areas: vec![plan.selected] });
                        edits.extend(plan.edits);
                        continue;
                    };
                    let to = cell(*to)?;
                    let held = state.session();
                    allowed(held.host(), GridArea::cell(to), calc_host::ProtectedEdit::Sheet)?;
                    edits.extend(held.prepare_pivot_at(&records, to).map_err(invalid)?);
                    areas.push(GridArea::cell(to));
                }
                ModelChange::ArrangePivot { at, arrangement } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Move the fields of a PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let table = crate::pivot_facts::table_at(held.host(), at).ok_or_else(|| invalid("Choose a cell inside the PivotTable"))?;
                    allowed(held.host(), table.area, calc_host::ProtectedEdit::PivotFilter)?;
                    let (rows, columns, pages, values) = crate::pivot_facts::axes(arrangement);
                    edits.extend(held.prepare_workbook_command(calc_host::WorkbookCommand::PivotSetLayout {
                        sheet: at.sheet(),
                        revision: held.host().revision().get(),
                        part: table.part.clone(),
                        rows,
                        columns,
                        pages,
                        values: Some(values),
                    }).map_err(refusal)?);
                    areas.push(table.area);
                    pivot_cache = Some(table.cache_id);
                }
                ModelChange::ChangePivot { at, change } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Change a PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let table = crate::pivot_facts::table_at(held.host(), at).ok_or_else(|| invalid("Choose a cell inside the PivotTable"))?;
                    // Another source reads its records anew, which a protected sheet refuses as it refuses Refresh.
                    let edit = if matches!(change, calc_skin::PivotEdit::Source(_) | calc_skin::PivotEdit::SourceText(_)) { calc_host::ProtectedEdit::Sheet } else { calc_host::ProtectedEdit::PivotFilter };
                    allowed(held.host(), table.area, edit)?;
                    edits.extend(crate::pivot_facts::change(held.host(), at, change)?);
                    areas.push(table.area);
                    pivot_cache = Some(table.cache_id);
                }
                ModelChange::MovePivot { at, to } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Move the PivotTable in a single workbook change"));
                    }
                    let (at, to) = (cell(*at)?, cell(*to)?);
                    let held = state.session();
                    let table = crate::pivot_facts::table_at(held.host(), at).ok_or_else(|| invalid("Choose a cell inside the PivotTable"))?;
                    allowed(held.host(), table.area, calc_host::ProtectedEdit::Sheet)?;
                    allowed(held.host(), GridArea::cell(to), calc_host::ProtectedEdit::Sheet)?;
                    // A move writes over its first cell, about which Excel asks a person first.
                    if held.host().model().cell(to).is_some() && !table.area.contains(to) {
                        return Err(invalid("There is already data in the first cell of the PivotTable's new place. Clear or move it first"));
                    }
                    edits.extend(held.prepare_workbook_command(calc_host::WorkbookCommand::PivotMove {
                        sheet: at.sheet(),
                        revision: held.host().revision().get(),
                        part: table.part.clone(),
                        destination: crate::pivot_facts::reference(held.host(), to)?,
                    }).map_err(refusal)?);
                    areas.push(table.area);
                    areas.push(GridArea::cell(to));
                    pivot_cache = Some(table.cache_id);
                }
                ModelChange::DeletePivot { at } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Delete the PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let table = crate::pivot_facts::table_at(held.host(), at).ok_or_else(|| invalid("Choose a cell inside the PivotTable"))?;
                    allowed(held.host(), table.area, calc_host::ProtectedEdit::Sheet)?;
                    let prepared = calc_host::prepare_pivot_delete(held.host(), at).map_err(invalid)?;
                    let cleared: Vec<_> = prepared.iter().filter_map(|edit| match edit {
                        calc_host::CellEdit::Clear { area } => Some(*area),
                        _ => None,
                    }).collect();
                    edits.extend(prepared);
                    areas.extend(cleared.iter().copied());
                    ranges_with_metadata.extend(cleared);
                }
                ModelChange::MovePivotToNewSheet { at } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Move the PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let session = state.session();
                    let table = crate::pivot_facts::table_at(session.host(), at).ok_or_else(|| invalid("Choose a cell inside the PivotTable"))?;
                    allowed(session.host(), table.area, calc_host::ProtectedEdit::Sheet)?;
                    let plan = session.prepare_pivot_move_to_new_sheet(at).map_err(invalid)?;
                    inserted = Some((Sheet::of(plan.sheet), plan.name));
                    show = Some(plan.sheet);
                    selection = Some(calc_host::Selection { active: Some(plan.selected.first()), areas: vec![plan.selected] });
                    edits.extend(plan.edits);
                }
                ModelChange::FilterPivot { at, field, shown } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Filter the PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let host = held.host();
                    allowed(host, GridArea::cell(at), calc_host::ProtectedEdit::PivotFilter)?;
                    let shown: Vec<_> = shown.iter().map(|&position| position as usize).collect();
                    if let Some(filtered) = calc_host::prepare_pivot_filter(host, at, *field as usize, &shown)
                        .map_err(|reason| Refusal::Excel { reason })?
                    {
                        edits.extend(filtered);
                        areas.push(GridArea::cell(at));
                        pivot_cache = calc_host::pivot_cache_at(host, at);
                    }
                }
                ModelChange::FilterPivotBy { at, field, rule } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Filter the PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let host = held.host();
                    allowed(host, GridArea::cell(at), calc_host::ProtectedEdit::PivotFilter)?;
                    let rule = rule.as_ref().map(crate::pivot_rule::to_host);
                    if let Some(filtered) = calc_host::prepare_pivot_rule(host, at, *field as usize, rule)
                        .map_err(|reason| Refusal::Excel { reason })?
                    {
                        edits.extend(filtered);
                        areas.push(GridArea::cell(at));
                        pivot_cache = calc_host::pivot_cache_at(host, at);
                    }
                }
                ModelChange::ExpandPivotItem { at, .. } | ModelChange::AddPivotInnerField { at, .. } => {
                    require_current_model(request, base.model)?;
                    if request.changes.len() != 1 {
                        return Err(invalid("Show or hide the items of a PivotTable in a single workbook change"));
                    }
                    let at = cell(*at)?;
                    let held = state.session();
                    let host = held.host();
                    allowed(host, GridArea::cell(at), calc_host::ProtectedEdit::PivotDetail)?;
                    let laid_out = match change {
                        ModelChange::ExpandPivotItem { expand, .. } => calc_host::prepare_pivot_expand(host, at, *expand),
                        ModelChange::AddPivotInnerField { field, .. } => {
                            calc_host::prepare_pivot_inner_field(host, at, *field as usize)
                        }
                        _ => unreachable!("only a label's changes enter this arm"),
                    }.map_err(|reason| Refusal::Excel { reason })?;
                    if !laid_out.is_empty() {
                        edits.extend(laid_out);
                        areas.push(GridArea::cell(at));
                        pivot_cache = before.definitions().pivots().tables().find(|table| table.area.contains(at))
                            .map(|table| table.cache_id);
                    }
                }
                ModelChange::SortOnTop { selected, at, by } => {
                    require_current_model(request, base.model)?;
                    let (selected, at) = (grid_area(*selected)?, cell(*at)?);
                    let held = state.session();
                    let host = held.host();
                    if host.protection_refuses(selected.sheet(), calc_host::ProtectedEdit::Sort(selected)).unwrap_or(true) {
                        return Err(Refusal::Protected(source_area(selected)));
                    }
                    let by = match by {
                        CellFilter::Value => {
                            return Err(invalid("Choose a fill, font color or icon to put on top"));
                        }
                        CellFilter::Fill => calc_host::MarkKind::Fill,
                        CellFilter::Font => calc_host::MarkKind::Font,
                        CellFilter::Icon => calc_host::MarkKind::Icon,
                    };
                    let (sorted, from, area) =
                        calc_host::prepare_sort_on_top(host, selected, at, by, base.model.0)
                            .map_err(|reason| Refusal::Excel { reason })?;
                    edits.extend(sorted);
                    shown_from.push(from);
                    areas.push(area);
                    // The list remembers its sort, also when every row stays.
                    filter_sheets.insert(area.sheet());
                    if !ranges_with_metadata.contains(&area) {
                        ranges_with_metadata.push(area);
                    }
                }
                ModelChange::SortRows {
                    selected,
                    keys,
                    header,
                    case_sensitive,
                    orders,
                } => {
                    require_current_model(request, base.model)?;
                    let selected = grid_area(*selected)?;
                    let held = state.session(); let host = held.host();
                    if host.protection_refuses(selected.sheet(), calc_host::ProtectedEdit::Sort(selected)).unwrap_or(true) {
                        return Err(Refusal::Protected(source_area(selected)));
                    }
                    let keys = keys.iter().map(|key| {
                        if key.column >= selected.column_count() {
                            return Err(invalid("Every sort key must lie inside the selected range"));
                        }
                        Ok(SortKey {
                            column: selected.first().column() + key.column,
                            descending: key.descending,
                        })
                    }).collect::<Result<Vec<_>, _>>()?;
                    let options = SortOptions { case_sensitive: *case_sensitive, custom_orders: orders.clone(), ..SortOptions::default() };
                    let (sorted, from) = prepare_sort_rows_from(host, selected, &keys, *header, base.model.0, &options)
                        .map_err(|reason| Refusal::Excel { reason })?;
                    edits.extend(sorted);
                    shown_from.push(from);
                    areas.push(selected);
                    filter_sheets.insert(selected.sheet());
                    if !ranges_with_metadata.contains(&selected) {
                        ranges_with_metadata.push(selected);
                    }
                }
            },
            Change::Presentation(change) => {
                if part.is_opaque() {
                    return Err(invalid("This workbook has an unreadable view part"));
                }
                let next = match change {
                    PresentationChange::Bind { anchor, source } => {
                        let binding = match source {
                            SourceRef::Cells { sheet, areas } if areas.len() == 1 => {
                                let area = grid_area(areas[0])?;
                                if Sheet::of(area.sheet()) != *sheet {
                                    return Err(invalid(
                                        "The anchor's address is on another sheet",
                                    ));
                                }
                                ViewAnchor::cells(*anchor, area)
                            }
                            SourceRef::Spill { anchor: at } => {
                                ViewAnchor::spill(*anchor, cell(*at)?)
                            }
                            SourceRef::Object { sheet, name } => {
                                let key = before.sheet_by_id(sheet.id())
                                    .filter(|_| state.session().host().has_named_chart(sheet.id(), name))
                                    .map(|entry| entry.key())
                                    .ok_or_else(|| invalid("The chart is unavailable"))?;
                                ViewAnchor::object(*anchor, key, name.clone())
                            }
                            SourceRef::Name { scope, name } => {
                                let scope = match scope {
                                    calc_skin::NameScope::Workbook => None,
                                    calc_skin::NameScope::Sheet(sheet) => Some(
                                        before
                                            .sheet_by_id(sheet.id())
                                            .ok_or_else(|| invalid("The name's sheet is unavailable"))?
                                            .key(),
                                    ),
                                };
                                let model_scope = match scope {
                                    None => calc_doc_model::NameScope::Workbook,
                                    Some(_) => match source {
                                        SourceRef::Name {
                                            scope: calc_skin::NameScope::Sheet(sheet),
                                            ..
                                        } => calc_doc_model::NameScope::Sheet(sheet.id()),
                                        _ => unreachable!("a sheet scope came from a sheet"),
                                    },
                                };
                                before
                                    .definitions()
                                    .name_table()
                                    .lookup(model_scope, name)
                                    .ok_or_else(|| invalid("The defined name is unavailable"))?;
                                ViewAnchor::named(
                                    *anchor,
                                    calc_doc_model::NamedTarget::Name { scope, name: name.clone() },
                                )
                            }
                            SourceRef::Table { name, part: calc_skin::TablePart::All } => {
                                let folded = calc_host::value::fold_workbook_name(name);
                                let table = before
                                    .definitions()
                                    .tables()
                                    .iter()
                                    .find(|table| calc_host::value::fold_workbook_name(&table.display_name) == folded)
                                    .ok_or_else(|| invalid("The table is unavailable"))?;
                                ViewAnchor::named(
                                    *anchor,
                                    calc_doc_model::NamedTarget::Table { name: table.display_name.clone() },
                                )
                            }
                            _ => return Err(unavailable("dc-aje2v", "This anchor source")),
                        };
                        if binding.object_target().is_none()
                            && binding.named_target().is_none()
                            && binding.area().is_none_or(|area| {
                                before.sheet_by_id(area.sheet()).is_none()
                                    && !inserted.as_ref().is_some_and(|(sheet, _)| sheet.id() == area.sheet())
                            })
                        {
                            return Err(invalid("The anchor's sheet is unavailable"));
                        }
                        part.clone().with_anchor(binding)
                    }
                    PresentationChange::RemoveAnchor { anchor } => {
                        part.clone().without_anchor(*anchor)
                    }
                    PresentationChange::PutNote { id, anchor, text } => {
                        if part.anchor(*anchor).is_none()
                            && !part.note(*id).is_some_and(|note| note.anchor == *anchor)
                        {
                            return Err(invalid("Choose an existing anchor for this note"));
                        }
                        part.clone().with_note(calc_doc_model::ViewNote {
                            id: *id,
                            anchor: *anchor,
                            text: text.clone(),
                        })
                    }
                    PresentationChange::RemoveNote { id } => part.clone().without_note(*id),
                    PresentationChange::CreateDoc {
                        doc,
                        expect_view_rev,
                        view,
                        sheet,
                        schema,
                        body,
                    } => {
                        if expect_view_rev.is_some_and(|expected| expected != base.view) {
                            return Err(invalid(
                                "The workbook presentation changed. Review the page again.",
                            ));
                        }
                        if part.document(*doc).is_some() {
                            return Err(invalid("This view document already exists"));
                        }
                        check_suggested(&view.0, *schema, body)?;
                        if suggests(&view.0) && part.documents().any(|held| held.view == view.0) {
                            return Err(invalid(format!("The workbook has a document {} already", view.0)));
                        }
                        let sheet = sheet
                            .map(|sheet| {
                                before
                                    .sheet_by_id(sheet.id())
                                    .map(|sheet| sheet.key())
                                    .ok_or_else(|| {
                                        invalid("The view document's worksheet is unavailable")
                                    })
                            })
                            .transpose()?;
                        part.clone().with_document(calc_doc_model::ViewDocument {
                            id: *doc,
                            view: view.0.clone(),
                            sheet,
                            schema: *schema,
                            body: encode_document(body)?,
                        })
                    }
                    PresentationChange::PatchDoc {
                        doc,
                        expect_view_rev,
                        body,
                    } => {
                        if *expect_view_rev != base.view {
                            return Err(invalid(
                                "The view document has changed. Reopen or retry the edit.",
                            ));
                        }
                        let mut document = part
                            .document(*doc)
                            .cloned()
                            .ok_or_else(|| invalid("This view document no longer exists"))?;
                        check_suggested(&document.view, document.schema, body)?;
                        document.body = encode_document(body)?;
                        part.clone().with_document(document)
                    }
                    PresentationChange::RemoveDoc { doc } => part.clone().without_document(*doc),
                    PresentationChange::KeepAppPage { doc, page, expect_view_rev } => {
                        if *expect_view_rev != base.view {
                            return Err(invalid("The workbook presentation changed. Review the App again."));
                        }
                        if part.document(*doc).is_some_and(|existing| existing.view != "app") {
                            return Err(invalid("The document ID belongs to another view"));
                        }
                        crate::query::verify_page_bindings(state, page)?;
                        part.clone().with_document(calc_doc_model::ViewDocument {
                            id: *doc,
                            view: "app".into(),
                            sheet: None,
                            schema: 1,
                            body: serde_json::to_string(page)
                                .map_err(|error| invalid(error.to_string()))?,
                        })
                    }
                    PresentationChange::KeepSkin { skin, expect_view_rev } => {
                        if *expect_view_rev != base.view {
                            return Err(invalid("The workbook presentation changed. Try on the skin again."));
                        }
                        if skin.level != Level::Workbook || skin.id.trim().is_empty() || skin.name.trim().is_empty() {
                            return Err(invalid("A workbook skin needs an ID and name"));
                        }
                        for page in skin.pages.values() {
                            crate::query::verify_page_bindings(state, page)?;
                        }
                        let body = serde_json::to_string(skin)
                            .map_err(|error| invalid(error.to_string()))?;
                        part.clone().with_skin(Some(calc_doc_model::ViewSkin {
                            id: skin.id.clone(),
                            body,
                        }))
                    }
                    PresentationChange::Trail { enabled } => {
                        let mut trail = part.trail().cloned().unwrap_or_default();
                        if trail.enabled == *enabled {
                            part.clone()
                        } else {
                            trail.enabled = *enabled;
                            part.clone().with_trail(Some(trail))
                        }
                    }
                    PresentationChange::PreferView { view, expect_view_rev } => {
                        if *expect_view_rev != base.view {
                            return Err(invalid("The view preferences have changed. Retry the edit."));
                        }
                        part.clone().with_preferred(view.as_ref().map(|view| view.0.clone()))
                    }
                };
                if next != part {
                    part = next;
                    presentation.push(change.clone());
                }
            }
        }
    }
    if !styled.is_empty() && request.changes.iter().any(|change| !matches!(
        change, Change::Model(ModelChange::Enter { .. } | ModelChange::PasteText { .. } | ModelChange::EnterStyled { .. } | ModelChange::SplitText { .. })
    )) {
        return Err(invalid("Paste the table as one workbook change"));
    }
    for alert in typed.iter().filter(|entry| entry.route == EntryRoute::Entered).filter_map(|entry| entry.alert.as_ref()) {
        warn(&mut warnings, alert);
    }
    // A batch that formats cells itself (an entry with a line break wraps its cell) keeps its own
    // formats: its style table is the one committed.
    if !typed.is_empty() && !edits.iter().any(|edit| matches!(edit, CellEdit::Styles(_))) {
        let mut formats = state.session().prepare_entry_formats(&typed).map_err(refusal)?;
        if !styled.is_empty() {
            crate::cell_format::style_entries(state.session().host(), &styled, &mut formats)?;
        }
        if !edits.iter().any(|edit| matches!(edit, CellEdit::AxisFormat(_))) {
            edits.extend(crate::cell_format::entry_width(state, &typed, &formats));
        }
        if !formats.is_empty() {
            // The cells whose format the preview reports, and the page redraws.
            ranges_with_metadata.extend(typed.iter().flat_map(|entry| &entry.edits).filter_map(|edit| match edit {
                CellEdit::Set { at, .. } => Some(GridArea::cell(*at)),
                CellEdit::Clear { area } if styled.contains_key(&area.first()) => Some(*area),
                _ => None,
            }));
            edits.extend(formats);
        }
    }
    if let Some(new) = &row_above {
        calc_host::new_row_follows(state.session().host(), &new.table, new.joined, &mut edits);
    }
    let merged = crate::cell_format::clipboard_merges(state.session().host(), &styled, &areas)?;
    for (block, merges) in merged {
        ranges_with_metadata.push(block);
        edits.extend(merges);
    }
    if let Some(entered) = pasted
        && paste_plan.is_none()
        && state.session().gives_way(entered)
        && calc_host::totals_give_way(state.session().host(), entered, &mut edits)
    {
        filter_sheets.insert(entered.sheet());
    }
    // What stands in the header or total row of a table changes the table.
    if paste_plan.is_none()
        && calc_host::follow_edges(state.session().host(), &mut edits).map_err(|reason| Refusal::Excel { reason })?
    {
        require_current_model(request, base.model)?;
        filter_sheets.extend(areas.iter().map(|area| area.sheet()));
    }
    if before.view_part().as_ref() == &part {
        presentation.clear();
    } else {
        edits.push(CellEdit::View(Arc::new(part)));
    }
    if request.changes.len() > 1 && one_sheet(request)
        && request.changes.iter().any(|change| matches!(change, Change::Model(ModelChange::DeleteSheet { .. } | ModelChange::SetSheetHidden { .. })))
    {
        // The worksheet goes last, after what belonged to it.
        edits.sort_by_key(|edit| matches!(edit, CellEdit::Sheet(calc_doc_model::SheetEdit::Remove { .. } | calc_doc_model::SheetEdit::SetVisibility { .. })));
    }
    let mut writes = Vec::new();
    let mut properties = scenario_changes;
    let after = if edits.is_empty() {
        before.clone()
    } else {
        let after = match &paste_plan {
            Some((paste, ..)) => state.session_mut().preview_skin_paste(paste),
            None => state.session_mut().preview_edits(&edits),
        }.map_err(refusal)?;
        if !judged.is_empty() {
            judge(state.session().host(), &after, &judged, &mut warnings)?;
        }
        if let [Change::Model(ModelChange::Enter { at, .. })] = request.changes[..] {
            let at = cell(at)?;
            if let Some(failure) = state.session().check_table_growth(&after, at) {
                answer(at, &failure, &mut warnings)?;
            }
        }
        if !ranges_with_metadata.is_empty() {
            properties.extend(range_properties(&before, &after, &ranges_with_metadata, &edits));
            if before.definitions().styles() != after.definitions().styles() {
                properties.extend(request.changes.iter().flat_map(|change| match change {
                    Change::Model(ModelChange::FormatCells { areas, format }) => format.number_format.iter()
                        .flat_map(|code| areas.iter().map(|&area| ModelPropertyDiff::NumberFormat { area, code: code.clone() })).collect(),
                    _ => Vec::new(),
                }));
            }
        }
        properties.extend(names.into_iter().filter_map(|name| name.diff(&after)));
        properties.extend(axis_properties(&before, &after, &edits));
        if let Some(cache_id) = pivot_cache {
            let affected: BTreeMap<_, _> = [&before, &after].into_iter()
                .flat_map(|root| root.definitions().pivots().tables())
                .filter(|table| table.cache_id == cache_id)
                .map(|table| ((table.area.first(), table.area.last()), table.area))
                .collect();
            properties.extend(affected.into_values().map(|area| ModelPropertyDiff::Scope {
                source: source_area(area),
                property: ModelProperty::PivotCache,
            }));
        }
        for sheet in filter_sheets {
            let old = before.definitions();
            let new = after.definitions();
            if old.auto_filter(sheet) != new.auto_filter(sheet)
                || !old.tables().iter().filter(|table| table.sheet == sheet)
                    .eq(new.tables().iter().filter(|table| table.sheet == sheet))
            {
                properties.push(ModelPropertyDiff::Scope {
                    source: SourceRef::Sheet(Sheet::of(sheet)),
                    property: ModelProperty::AutoFilter,
                });
            }
        }
        if let Some((_, true, cell_move)) = &paste_plan {
            if let Some((from, to)) = *cell_move {
                properties.push(ModelPropertyDiff::CellMoved { from, to });
            }
            properties.extend(crate::names::moved(&before, &after, &edits));
            for anchor in after.view_part().anchors() {
                if before.view_part().anchor(anchor.id) == Some(anchor) { continue; }
                if let Some(area) = anchor.area() {
                    let source = if anchor.spill {
                        SourceRef::Spill { anchor: Key::of(area.first()) }
                    } else {
                        source_area(area)
                    };
                    presentation.push(PresentationChange::Bind { anchor: anchor.id, source });
                }
            }
        }
        let mut changed = BTreeSet::new();
        for area in areas {
            for root in [&before, &after] {
                if let Some(cells) = root.cells(area) {
                    changed.extend(cells.map(|(at, _)| at));
                }
            }
        }
        for at in changed {
            let old = before.cell(at);
            let new = after.cell(at);
            if old != new {
                writes.push(ModelWriteDiff {
                    at: Key::of(at),
                    before: old.map(|input| entry_text(Some(input))),
                    after: new.map(|input| entry_text(Some(input))),
                });
            }
        }
        after
    };
    if let Some((sheet, name)) = inserted {
        properties.push(ModelPropertyDiff::WorksheetInserted { sheet, name });
    }
    for edit in &edits {
        // What an axis change does to the charts is listed with the axis (`axis_properties`).
        let drawn = match edit {
            CellEdit::Charts { sheet, .. } => Some((*sheet, ModelProperty::Charts)),
            CellEdit::Sparklines { sheet, .. } => Some((*sheet, ModelProperty::Sparklines)),
            CellEdit::Shapes { sheet, .. } | CellEdit::Stacking { sheet, .. } => Some((*sheet, ModelProperty::Shapes)),
            _ => None,
        };
        if let Some((sheet, property)) = drawn {
            let (old, new) = (before.definitions(), after.definitions());
            let scope = ModelPropertyDiff::Scope { source: SourceRef::Sheet(Sheet::of(sheet)), property };
            if (old.charts(sheet) != new.charts(sheet) || old.sparklines(sheet) != new.sparklines(sheet)
                || old.shapes(sheet) != new.shapes(sheet))
                && !properties.contains(&scope)
            {
                properties.push(scope);
            }
        }
        if let CellEdit::Sheet(calc_doc_model::SheetEdit::Rename { sheet, .. }) = edit
            && let (Some(prior), Some(next)) = (before.sheet_by_id(*sheet), after.sheet_by_id(*sheet))
            && prior.name().text() != next.name().text()
        {
            properties.push(ModelPropertyDiff::WorksheetRenamed {
                sheet: Sheet::of(*sheet),
                before: prior.name().text().to_string_lossy(),
                after: next.name().text().to_string_lossy(),
            });
        }
        if let CellEdit::TabColor { sheet, .. } = edit
            && before.definitions().tab_color(*sheet) != after.definitions().tab_color(*sheet)
        {
            properties.push(ModelPropertyDiff::Scope {
                source: SourceRef::Sheet(Sheet::of(*sheet)),
                property: ModelProperty::Worksheets,
            });
        }
        // A moved, deleted, hidden or unhidden sheet changes the workbook (dc-e0v7r).
        if let CellEdit::Sheet(
            calc_doc_model::SheetEdit::Move { sheet, .. }
            | calc_doc_model::SheetEdit::Remove { sheet }
            | calc_doc_model::SheetEdit::SetVisibility { sheet, .. },
        ) = edit
        {
            let order = |root: &calc_doc_model::ModelRoot| root.sheets().iter()
                .map(|entry| (entry.id(), entry.visibility())).collect::<Vec<_>>();
            if order(&before) != order(&after) {
                properties.push(ModelPropertyDiff::Scope {
                    source: SourceRef::Sheet(Sheet::of(*sheet)),
                    property: ModelProperty::Worksheets,
                });
            }
        }
    }
    if before.definitions().iteration() != after.definitions().iteration() {
        properties.push(ModelPropertyDiff::Scope { source: SourceRef::Workbook, property: ModelProperty::Iteration });
    }
    if let Some(sheet) = page_setup {
        properties.push(ModelPropertyDiff::Scope {
            source: SourceRef::Sheet(sheet),
            property: ModelProperty::PageSetup,
        });
    }
    if let Some(sheet) = structure {
        properties.push(ModelPropertyDiff::Scope {
            source: SourceRef::Sheet(sheet),
            property: ModelProperty::RowsAndColumns,
        });
    }
    let preview = Preview {
        base,
        writes,
        properties,
        effects: Vec::new(),
        presentation,
        warnings,
        refusal: None,
    };
    let change = match paste_plan {
        Some((paste, ..)) => {
            let moved = state.session().prepare_skin_move(&paste).map_err(refusal)?;
            PreparedChange::Paste(paste, moved)
        }
        None => PreparedChange::Edits(edits),
    };
    Ok(Prepared { change, preview, after, show, selection, copied: sheet_copy, unconfirmed, pasted, shown_from })
}

fn prepare_entry(session: &HostSession, at: CellKey, text: &str) -> Result<Vec<CellEdit>, Refusal> {
    Ok(prepare_typed(session, at, text, false)?.edits)
}

/// `together`: with other entries of the batch, which [`judge`] asks the rules of data validation about.
fn prepare_typed(session: &HostSession, at: CellKey, text: &str, together: bool) -> Result<TypedEntry, Refusal> {
    let entry = if together { session.prepare_typed_together(at, text) } else { session.prepare_typed(at, text, &[GridArea::cell(at)]) };
    entry.map_err(|error| entry_refusal(at, error))
}

fn entry_refusal(at: CellKey, error: IntentError) -> Refusal {
    match error {
        IntentError::Validation(failure) => Refusal::Validation {
            target: source_area(GridArea::cell(at)),
            reason: failure.to_string(),
        },
        other => refusal(other),
    }
}

fn literal_input(value: &RawValue) -> Result<CellInput, Refusal> {
    match value {
        RawValue::Number { bits } => FiniteNumber::from_bits(*bits).map(CellInput::Number),
        RawValue::Text(units) => CellText::new(ExcelText::from_utf16_code_units(units.clone())).map(CellInput::Text),
        RawValue::Logical(logical) => Some(CellInput::Logical(*logical)),
        RawValue::Error(code) => WorksheetErrorCode::all().into_iter()
            .find(|error| error.excel_spelling() == code).map(CellInput::Error),
        RawValue::Blank | RawValue::Other { .. } => None,
    }.ok_or_else(|| unavailable("dc-s2xup", "Copying this worksheet value into a draft"))
}

fn prepare_literal(session: &HostSession, at: CellKey, text: &str, together: bool) -> Result<TypedEntry, Refusal> {
    literal_target(session, at)?;
    let entry = prepare_typed(session, at, text, together)?;
    if entry.edits.iter().any(|edit| match edit {
        CellEdit::Clear { .. } => false,
        CellEdit::Set { input, .. } => matches!(input, CellInput::Formula(_)),
        _ => true,
    }) {
        return Err(invalid("A page input accepts literal values"));
    }
    Ok(entry)
}

fn literal_target(session: &HostSession, at: CellKey) -> Result<(), Refusal> {
    rules(session, at)?;
    if matches!(session.host().model().cell(at), Some(CellInput::Formula(_))) {
        return Err(Refusal::Protected(source_area(GridArea::cell(at))));
    }
    Ok(())
}

enum ScenarioCells<'a> {
    Bindings(&'a [Bound]),
    Areas(&'a [Area]),
    Values(&'a [(Key, RawValue)]),
}

fn scenario_records(state: &State, sheet: Sheet, edits: &[CellEdit]) -> Result<(SheetId, WorksheetScenarios), Refusal> {
    let held = state.session(); let host = held.host();
    let id = crate::query::checked_sheet(host, sheet)?;
    let records = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Scenarios { sheet, records } if *sheet == id => Some(records.as_ref()),
        _ => None,
    }).unwrap_or_else(|| host.model().definitions().scenarios(id)).cloned().unwrap_or_default();
    Ok((id, records))
}

fn scenario_name(name: &str) -> Result<String, Refusal> {
    if name.is_empty() || name.encode_utf16().count() > 255 {
        return Err(invalid("Enter a scenario name of 1–255 characters"));
    }
    Ok(calc_doc_model::value::fold_workbook_name(name))
}

/// The place of the scenario of this name among those of a worksheet. Capitals don't make another name, but a file may
/// have two that differ only in them.
fn scenario_place<'a>(mut names: impl Iterator<Item = &'a str> + Clone, name: &str) -> Option<usize> {
    let folded = calc_doc_model::value::fold_workbook_name(name);
    names.clone().position(|known| known == name)
        .or_else(|| names.position(|known| calc_doc_model::value::fold_workbook_name(known) == folded))
}

fn edit_scenario(state: &State, scenario: &ScenarioRef, change: &ScenarioChange, edits: &mut Vec<CellEdit>) -> Result<Option<ModelPropertyDiff>, Refusal> {
    let (id, mut records) = scenario_records(state, scenario.sheet, edits)?;
    if records.unread != 0 {
        return Err(unavailable("dc-s2xup", "Editing unread Scenario Manager records"));
    }
    let i = scenario_place(records.entries.iter().map(|record| record.name.as_str()), &scenario.name)
        .ok_or_else(|| invalid("The worksheet scenario is unavailable"))?;
    // Anyone may add a scenario to a protected sheet; "Edit scenarios" is for those that prevent changes.
    if records.entries[i].locked && crate::inventory::scenarios_protected(state.session().host(), id) {
        return Err(Refusal::Protected(SourceRef::Sheet(scenario.sheet)));
    }
    match change {
        ScenarioChange::Rename { to } => {
            if *to == records.entries[i].name {
                return Ok(None);
            }
            let folded = scenario_name(to)?;
            if records.entries.iter().enumerate().any(|(index, known)| {
                index != i && calc_doc_model::value::fold_workbook_name(&known.name) == folded
            }) {
                return Err(invalid("A scenario with that name already exists on the worksheet"));
            }
            records.entries[i].name = to.clone();
        }
        ScenarioChange::Remove => {
            records.entries.remove(i);
        }
        ScenarioChange::Values { values } => {
            // A value that stays as it was is not judged again: a rule made since then is for entering it in the cell.
            let held = state.session();
            let mut kept = Vec::new();
            let mut fresh = Vec::new();
            for (at, value) in values {
                let own = cell(*at)?;
                let same = records.entries[i].inputs.iter().find(|input| {
                    input.at == own && !input.deleted
                        && String::from_utf16(input.value.utf16_code_units()).ok()
                            .and_then(|text| scenario_value(&held, own, &text)).as_ref() == Some(value)
                });
                match same {
                    Some(input) => kept.push(input.clone()),
                    None => fresh.push((*at, value.clone())),
                }
            }
            if !fresh.is_empty() || kept.is_empty() {
                kept.extend(scenario_inputs(state, id, given_values(&fresh)?)?.0);
            }
            if kept.len() > 32 {
                return Err(invalid("Choose 1–32 changing cells on the worksheet"));
            }
            kept.sort_by_key(|input| input.at);
            kept.dedup_by_key(|input| input.at);
            records.entries[i].inputs = kept;
        }
    }
    let records = (!records.entries.is_empty()).then_some(records);
    edits.push(CellEdit::Scenarios { sheet: id, records });
    Ok(Some(ModelPropertyDiff::EditedScenario { scenario: scenario.clone(), change: change.clone() }))
}

fn save_scenario(
    state: &State,
    scenario: &ScenarioRef,
    source: ScenarioCells<'_>,
    edits: &mut Vec<CellEdit>,
) -> Result<ModelPropertyDiff, Refusal> {
    let held = state.session(); let host = held.host();
    let (id, mut records) = scenario_records(state, scenario.sheet, edits)?;
    let folded = scenario_name(&scenario.name)?;
    if records.unread != 0 {
        return Err(unavailable("dc-zh096", "Adding a scenario to unread Scenario Manager records"));
    }
    if records.entries.iter().any(|known| calc_doc_model::value::fold_workbook_name(&known.name) == folded) {
        return Err(invalid("A scenario with that name already exists on the worksheet"));
    }
    let mut cells = BTreeSet::new();
    let mut given = None;
    let invalid_count = || invalid("Choose 1–32 changing cells on the worksheet");
    match source {
        ScenarioCells::Bindings(inputs) => {
            for bound in inputs {
                let at = crate::query::bound_cell(state, bound)?;
                if at.sheet() == id {
                    cells.insert(at);
                }
            }
        }
        ScenarioCells::Areas(areas) => {
            for &area in areas {
                let area = grid_area(area)?;
                if area.sheet() != id || area.cell_count() > 32 {
                    return Err(invalid_count());
                }
                let (first, last) = (area.first(), area.last());
                for row in first.row()..=last.row() {
                    for column in first.column()..=last.column() {
                        cells.insert(CellKey::new(id, row, column).expect("inside the selected area"));
                        if cells.len() > 32 {
                            return Err(invalid_count());
                        }
                    }
                }
            }
        }
        ScenarioCells::Values(values) => given = Some(given_values(values)?),
    }
    let current = || cells.into_iter().map(|at| (at, host.model().cell(at).cloned())).collect();
    let (changing, values) = scenario_inputs(state, id, given.unwrap_or_else(current))?;
    records.entries.push(WorksheetScenario {
        source_index: None,
        name: scenario.name.clone(),
        user: None,
        comment: None,
        hidden: false,
        // Prevent changes is on for a new scenario (Scenarios.Add: Locked is True when omitted).
        locked: true,
        inputs: changing,
        serial: Default::default(),
    });
    edits.push(CellEdit::Scenarios { sheet: id, records: Some(records) });
    Ok(ModelPropertyDiff::AddedScenario { scenario: scenario.clone(), values })
}

/// The changing cells of a scenario with these values, and each cell with its value as a person enters it. Each must
/// give the exact value back when the scenario is shown.
fn scenario_inputs(
    state: &State,
    sheet: SheetId,
    cells: BTreeMap<CellKey, Option<CellInput>>,
) -> Result<(Vec<ScenarioInput>, Vec<(Key, String)>), Refusal> {
    if !(1..=32).contains(&cells.len()) || cells.keys().any(|at| at.sheet() != sheet) {
        return Err(invalid("Choose 1–32 changing cells on the worksheet"));
    }
    let held = state.session(); let host = held.host();
    let mut changing = Vec::with_capacity(cells.len());
    let mut values = Vec::with_capacity(cells.len());
    for (at, wanted) in cells {
        let wanted = wanted.as_ref();
        let display = entry_text(wanted);
        let text = match wanted {
            Some(CellInput::Text(text)) => {
                let text = String::from_utf16(text.text().utf16_code_units())
                    .map_err(|_| unavailable("dc-zh096", "This scenario’s input text"))?;
                format!("'{text}")
            }
            _ => display.clone(),
        };
        let replay = prepare_literal(&state.session(), at, &text, false)?;
        let same = match replay.edits.as_slice() {
            [CellEdit::Set { input, .. }] => Some(input) == wanted,
            [CellEdit::Clear { .. }] => wanted.is_none(),
            _ => false,
        };
        let value: Vec<u16> = text.encode_utf16().collect();
        if value.len() > 255 || !same {
            return Err(unavailable("dc-zh096", "Storing this changing cell exactly in Excel Scenario Manager"));
        }
        let number_format = host.styles().cell_formats.get(host.cell_style(at) as usize)
            .and_then(|format| format.number_format_id).unwrap_or(0);
        changing.push(ScenarioInput {
            at, value: calc_doc_model::value::ExcelText::from_utf16_code_units(value),
            number_format, deleted: false, undone: false,
        });
        values.push((Key::of(at), display));
    }
    Ok((changing, values))
}

/// The values a view gives for a scenario's changing cells.
fn given_values(values: &[(Key, RawValue)]) -> Result<BTreeMap<CellKey, Option<CellInput>>, Refusal> {
    values.iter().map(|(at, value)| {
        let input = if *value == RawValue::Blank { None } else { Some(literal_input(value)?) };
        Ok((cell(*at)?, input))
    }).collect()
}

/// The value that a scenario's text gives its changing cell, also when the cell's data validation takes it no more:
/// Excel keeps such a value in the scenario.
pub(crate) fn scenario_value(session: &HostSession, at: CellKey, text: &str) -> Option<RawValue> {
    match prepare_typed(session, at, text, true).ok()?.edits.as_slice() {
        [CellEdit::Set { input, .. }] => Some(match input {
            CellInput::Number(number) => RawValue::Number { bits: number.get().to_bits() },
            CellInput::Text(text) => RawValue::Text(text.text().utf16_code_units().to_vec()),
            CellInput::Logical(value) => RawValue::Logical(*value),
            CellInput::Error(code) => RawValue::Error(code.excel_spelling().into()),
            CellInput::Formula(_) => return None,
        }),
        [CellEdit::Clear { .. }] => Some(RawValue::Blank),
        _ => None,
    }
}

/// Whether a view document belongs to what the workbook suggests of its window: the arrangement, or a view of
/// the workbook's own. There is one of each.
fn suggests(tag: &str) -> bool {
    tag == calc_skin::Arrangement::DOCUMENT || tag.starts_with("custom.")
}

/// Nothing goes into the file that a recipient could not read. Whether they have what it names is seen there.
fn check_suggested(tag: &str, schema: u32, body: &serde_json::Value) -> Result<(), Refusal> {
    if !suggests(tag) {
        return Ok(());
    }
    if schema != 1 {
        return Err(invalid(format!("{tag} · A later version of DNA Calc wrote this document")));
    }
    let read = |error: serde_json::Error| invalid(format!("{tag} · {error}"));
    if tag == calc_skin::Arrangement::DOCUMENT {
        <calc_skin::Arrangement as serde::Deserialize>::deserialize(body).map_err(read)?;
    } else if <calc_skin::ViewManifest as serde::Deserialize>::deserialize(body).map_err(read)?.id.0 != tag {
        return Err(invalid(format!("{tag} · The document holds another view")));
    }
    Ok(())
}

fn encode_document(body: &serde_json::Value) -> Result<String, Refusal> {
    serde_json::to_string(body).map_err(|error| invalid(error.to_string()))
}

/// Whether the change inserts, renames, moves, deletes, hides or unhides a sheet.
pub(crate) fn changes_sheets(batch: &Batch) -> bool {
    batch.changes.iter().any(|change| matches!(change, Change::Model(
        ModelChange::InsertWorksheet { .. }
            | ModelChange::InsertWorksheetBefore { .. }
            | ModelChange::InsertWorksheetAfter { .. }
            | ModelChange::CopySheet { .. }
            | ModelChange::ShowPivotDetail { .. }
            | ModelChange::ListPivotFormulas { .. }
            | ModelChange::ShowPivotPage { .. }
            | ModelChange::InsertPivot { to: None, .. }
            | ModelChange::InsertPivotFrom { to: None, .. }
            | ModelChange::MovePivotToNewSheet { .. }
            | ModelChange::DeletePivot { .. }
            | ModelChange::MoveChart { .. }
            | ModelChange::InsertChartSheet { .. }
            | ModelChange::RenameSheet { .. }
            | ModelChange::MoveSheet { .. }
            | ModelChange::DeleteSheet { .. }
            | ModelChange::SetSheetHidden { .. },
    )))
}

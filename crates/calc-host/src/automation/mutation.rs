//! Writes enter the session once, so transaction, undo, recalculation and events are shared
//! with every other Automation client. Invocation contexts never reach this ingress.
use super::*;
use crate::{
    CellEdit, CellInput, HostProgress, HostState, SessionCommand, TableChange, WorkbookCommand,
};
use calc_doc_model::FiniteNumber;
use calc_func::locale::{DateSystem, ymd_from_excel_serial};
use std::collections::{BTreeMap, HashMap};

const XL_SET_OWNER: &str = "dc-17spk.17";

/// What a table-aware pre-step leaves of a `Range.Value` write.
pub(super) enum PreWrite {
    /// Write the range as given.
    Same,
    /// Write this range instead (the part the table's own commands did not take).
    Replace(ReferenceLike),
    /// Nothing is left to write.
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RangeValueMode {
    Value,
    Value2,
    /// Records of a database: a text stays the text it is, a date gets a date format.
    Records,
}

/// An edit the workbook refused: Excel's own error where it refuses with the same sentence, else not modelled.
pub(super) fn refused_edit(reason: String, owner: &'static str) -> AutoError {
    match crate::tables::says::found_in(&reason) {
        Some(sentence) => AutoError::excel(1004, sentence),
        // `=SUM(1;2)`, `=1+`: no formula in Excel either.
        None if reason.contains("sets a formula the parser reads with a diagnostic") => {
            AutoError::excel(1004, "Application-defined or object-defined error")
        }
        None => AutoError::not_modelled(reason, owner),
    }
}

impl WorkbookAutomation {
    /// The sheet a C API macro's reference means when it names none.
    pub fn macro_sheet(&self) -> Option<SheetId> {
        self.book_active(&*self.metadata().ok()?).map(|at| at.sheet())
    }
    /// `[Book]Sheet`, as the C API's `xlSheetNm` spells it.
    pub fn sheet_with_book(&self, sheet: SheetId) -> Result<String, AutoError> {
        let meta = self.metadata()?;
        Ok(format!("[{}]{}", super::book_name(&self.book_full_name(&meta)), super::sheet_name(&meta, sheet)?))
    }
    /// The name of a sheet of this workbook, alone.
    pub fn xl_sheet_name(&self, sheet: SheetId) -> Result<String, AutoError> {
        let meta = self.metadata()?;
        super::sheet_name(&meta, sheet)
    }
    /// The sheet with this name, alone or as [`Self::sheet_with_book`] spells it.
    pub fn sheet_by_text(&self, name: &str) -> Option<SheetId> {
        let meta = self.metadata().ok()?;
        let name = match name.strip_prefix('[').and_then(|name| name.split_once(']')) {
            Some((book, _)) if !calc_value::workbook_names_equal(book, super::book_name(&self.book_full_name(&meta))) => {
                return None;
            }
            Some((_, sheet)) => sheet,
            None => name,
        };
        let sheets = meta.model.sheets().iter();
        sheets.map(|sheet| sheet.id()).find(|sheet| {
            super::sheet_name(&meta, *sheet).is_ok_and(|own| calc_value::workbook_names_equal(&own, name))
        })
    }
    /// The values the cells of a C API reference show, for a macro's `xlCoerce`.
    pub fn xl_coerce(&self, reference: &ReferenceLike) -> Result<CalcValue, AutoError> {
        let [area] = reference.areas() else {
            return Ok(CalcValue::error(WorksheetErrorCode::Value));
        };
        self.with_access(|access| match access {
            super::Access::Session(session, strict) => super::read_session(session, *area, strict),
            super::Access::Invocation(_) => Err(AutoError::not_modelled("xlCoerce of a macro in a formula", XL_SET_OWNER)),
        })
    }
    /// A worksheet function that a macro of an add-in calls (`xlfSum`, `xlfNow`). It reads the cells of this workbook, and
    /// the clock as it is now.
    pub fn xl_worksheet(&self, name: &str, operands: &[CalcValue]) -> Result<CalcValue, AutoError> {
        let target = calc_func::catalogue().resolve_surface(calc_func::Notation::Call, name)
            .map_err(|_| AutoError::not_modelled(format!("the function {name} in a macro"), "dc-snz.2"))?;
        let now = self.runtime().local_time();
        self.with_access(|access| match access {
            super::Access::Session(session, strict) => {
                let operands = operands.iter().enumerate().map(|(at, operand)| match operand.as_reference() {
                    Some(own) if target.parameter_class(at) == Some(calc_func::ParameterClass::Value) => match own.areas() {
                        [area] => super::read_session(session, *area, strict),
                        _ => Ok(CalcValue::error(WorksheetErrorCode::Value)),
                    },
                    _ => Ok(operand.clone()),
                });
                let operands = operands.collect::<Result<Vec<_>, _>>()?;
                super::function_on(session, strict, target, name, &operands, now, None)
            }
            super::Access::Invocation(_) => Err(AutoError::not_modelled("a worksheet function of a macro in a formula", "dc-snz.2")),
        })
    }
    /// `xlfEvaluate` in a command of an add-in: a reference stays one, and `!B38` is on the active sheet, as on a macro sheet.
    pub fn xl_evaluate(&self, expression: &str) -> Result<CalcValue, AutoError> {
        use calc_engine::{InspectionRefusal, NotModeled};
        let text = expression.strip_prefix('=').unwrap_or(expression).trim();
        let text = text.strip_prefix('!').unwrap_or(text);
        let refused = |why: String| AutoError::not_modelled(format!("EVALUATE of {expression}: {why}"), "dc-snz.2");
        let sheet = self.macro_sheet().ok_or_else(|| refused("no worksheet is active".into()))?;
        let anchor = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
        self.with_access(|access| match access {
            super::Access::Session(session, _) => {
                if let calc_fml::reference::TextReference::Area(area) = session.host().resolve_reference_text(anchor, text) {
                    return Ok(CalcValue::reference(ReferenceLike::area(area)));
                }
                let open = session.host().inspect_formula(anchor).map_err(|why| refused(why.to_string()))?;
                match open.evaluate_reference(&format!("={text}")) {
                    Ok(value) => Ok(value),
                    Err(InspectionRefusal::NotModeled(NotModeled::Compile(calc_fml::CompileError::Rejected { .. }))) => {
                        Ok(CalcValue::error(WorksheetErrorCode::Value))
                    }
                    Err(why) => Err(refused(crate::inspection_reason(&why).to_string())),
                }
            }
            super::Access::Invocation(_) => Err(refused("a macro in a formula".into())),
        })
    }
    /// The cells the person has selected, or the active cell, for the C API's `xlfSelection` and `xlfActiveCell`.
    pub fn xl_selected(&self, whole: bool) -> Result<ReferenceLike, AutoError> {
        let meta = self.metadata()?;
        let window = self.selection_window(&self.application(), &meta);
        let selection = self.runtime().windows.selection_cell(window).borrow().current.clone();
        if whole && !selection.areas.is_empty() {
            return ReferenceLike::from_areas(selection.areas).map_err(|why| AutoError::excel(1004, why.to_string()));
        }
        let active = selection.active.or_else(|| self.book_active(&meta));
        active.map(ReferenceLike::cell).ok_or_else(|| AutoError::excel(1004, "no cell is active"))
    }
    /// Whether a chart sheet is in front.
    pub fn xl_chart_is_active(&self) -> Result<bool, AutoError> {
        self.with_access(|access| Ok(matches!(access, super::Access::Session(session, _) if session.active_chart().is_some())))
    }
    /// What an information function of the macro language answers a command of an add-in (`xlfGetCell` and the others).
    pub fn xl_information(&self, function: i32, operands: &[CalcValue]) -> Result<Result<CalcValue, (i32, String)>, AutoError> {
        let selected = self.xl_selected(false).ok().map(|own| own.areas()[0].first());
        let shown = self.macro_sheet();
        self.with_access(|access| match access {
            super::Access::Session(session, strict) => {
                let own = session.host().user_view();
                let view = own.map(|own| calc_func::UserView {
                    active_sheet: shown.unwrap_or(own.active_sheet),
                    selection: selected.unwrap_or(own.selection),
                    ..own
                });
                let mut read = |at| super::read_session(session, GridArea::cell(at), strict).map_err(|why| why.description());
                let program = super::information::ProgramView::of(session.host());
                let mut asking = super::information::Asking { host: session.host(), home: None, view, program: &program, spills: &[], read: &mut read };
                Ok(super::information::answer(&mut asking, function, operands))
            }
            super::Access::Invocation(_) => Err(AutoError::not_modelled("an information function of a macro in a formula", XL_SET_OWNER)),
        })
    }
    /// Writes constants into a C API reference through the workbook session.
    pub fn xl_set(
        &self,
        destination: &ReferenceLike,
        source: Option<&CalcValue>,
    ) -> Result<(), AutoError> {
        let rejected = || AutoError::excel(1004, "xlSet cannot write the destination");
        let [area] = destination.areas() else {
            return Err(rejected());
        };
        self.with_write(|session| {
            self.guard_area(session, *area)?;
            let host = session.host();
            // Over the first cell of a dynamic array a value may be written: the array goes with its formula.
            let spill = |array: GridArea| {
                area.contains(array.first()) && super::range_facts::legacy_arrays(host, array).next().is_none()
            };
            let whole = crate::copy::check_array_destination(host, *area, spill);
            crate::check_destination(host, *area, crate::PasteMode::All).and(whole).map_err(|error| {
                match error {
                    crate::CopyRefusal::PartialSpill { .. } | crate::CopyRefusal::Protected => {
                        rejected()
                    }
                    _ => AutoError::not_modelled(
                        format!("xlSet destination: {error:?}"),
                        XL_SET_OWNER,
                    ),
                }
            })?;
            let definitions = host.model().definitions();
            // An array that the area holds whole goes, as when a value is typed over it: `whole` refused a part of one.
            // A table's header names its columns, so only its other rows take plain values.
            let header = |table: &calc_doc_model::Table| {
                table.header_rows > 0 && area.first().row() < table.area.first().row() + table.header_rows
            };
            if definitions
                .tables()
                .iter()
                .any(|table| table.area.intersection(*area).is_some() && header(table))
                || definitions
                    .pivots()
                    .tables()
                    .any(|pivot| pivot.area.intersection(*area).is_some())
                || host
                    .merged_areas(area.sheet())
                    .iter()
                    .any(|merged| merged.intersection(*area).is_some())
            {
                return Err(AutoError::not_modelled(
                    "xlSet into a table's header, a pivot table or a merge",
                    XL_SET_OWNER,
                ));
            }
            let empty = CalcValue::empty();
            let mut edits: Vec<CellEdit> =
                super::range_facts::legacy_arrays(host, *area).map(|area| CellEdit::Clear { area }).collect();
            edits.extend(xl_set_edits(*area, source.unwrap_or(&empty))?);
            let receipt = session.execute(SessionCommand::Edit { edits });
            let committed = receipt
                .committed
                .as_ref()
                .filter(|commit| commit.base() != commit.revision())
                .map(|commit| commit.revision().get());
            if receipt.accepted() || committed.is_some() {
                if !session.macro_history_running() {
                    session.discard_undo_history();
                }
                self.context_changed(session);
            }
            let result = match receipt.error {
                Some(error) => Err(AutoError::not_modelled(
                    format!("xlSet: {error}"),
                    XL_SET_OWNER,
                )),
                None => Self::settle_as(session, receipt.recalc, "xlSet"),
            };
            match (result, committed) {
                (Err(cause), Some(revision)) => Err(AutoError::AfterCommit {
                    revision,
                    cause: Box::new(cause),
                }),
                (result, _) => result.map(|()| AutoValue::Empty),
            }
        })
        .map(|_| ())
    }

    pub(super) fn register_mutation(handlers: &mut Handlers<Self>) {
        handlers.on("Workbook", "RefreshAll", InvokeKind::Method, Self::refresh_all);
        handlers.on("Application", "Undo", InvokeKind::Method, Self::undo_worksheet_entry);
        handlers.on("Range", "Value", InvokeKind::Put, Self::put_value);
        handlers.on("Range", "Value2", InvokeKind::Put, Self::put_value2);
        handlers.on("Range", "CopyFromRecordset", InvokeKind::Method, Self::copy_from_recordset);
        handlers.on("Range", "_Default", InvokeKind::Put, Self::put_default);
        handlers.on("Range", "Item", InvokeKind::Put, Self::put_item);
        handlers.on("Range", "Clear", InvokeKind::Method, Self::clear_range);
        handlers.on("Range", "ClearComments", InvokeKind::Method, Self::clear_comments);
        handlers.on(
            "Range",
            "ClearContents",
            InvokeKind::Method,
            Self::clear_contents,
        );
        handlers.on(
            "Range",
            "Calculate",
            InvokeKind::Method,
            Self::calculate_range,
        );
        handlers.on(
            "Worksheet",
            "Calculate",
            InvokeKind::Method,
            Self::calculate_sheet,
        );
        handlers.on(
            "Application",
            "Calculate",
            InvokeKind::Method,
            Self::calculate,
        );
        handlers.on(
            "Application",
            "CalculateFull",
            InvokeKind::Method,
            Self::calculate_full,
        );
        handlers.on(
            "Application",
            "CalculateFullRebuild",
            InvokeKind::Method,
            Self::calculate_rebuild,
        );
    }

    /// The queries first, then the PivotTables that may stand on them.
    fn refresh_all(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let mut pivots_only = false;
        self.with_target(target, |_, meta| {
            let definitions = meta.model.definitions();
            pivots_only = definitions.data_model().is_none() && definitions.pivots().tables().next().is_some();
            Ok(AutoValue::Empty)
        })?;
        if self.refresh_text_queries(target)? || pivots_only && self.held_queries(target).is_ok_and(|queries| queries.connections.is_empty()) {
            let AutoValue::Object(caches) = self.invoke_named(target, "PivotCaches", InvokeKind::Method, &[])? else {
                return Err(AutoError::excel(1004, "Method 'RefreshAll' of object '_Workbook' failed"));
            };
            let count = geometry::integer(&self.invoke_named(&caches, "Count", InvokeKind::Get, &[])?)?;
            for at in 1..=count {
                if let AutoValue::Object(cache) = self.invoke_named(&caches, "Item", InvokeKind::Method, &[AutoValue::I4(at as i32)])? {
                    self.invoke_named(&cache, "Refresh", InvokeKind::Method, &[])?;
                }
            }
            return Ok(AutoValue::Empty);
        }
        let nothing = |meta: &BookView| {
            let definitions = meta.model.definitions();
            definitions.data_model().is_none() && definitions.pivots().tables().next().is_none()
        };
        if let AutoValue::Bool(true) = self.with_target(target, |_, meta| Ok(AutoValue::Bool(nothing(meta))))? {
            return no_args(call).map(|()| AutoValue::Empty);
        }
        self.mutate_with_owner(target, call, "dc-op3is", |session, _| {
            no_args(call)?;
            Ok(SessionCommand::Command(WorkbookCommand::RefreshAll {
                revision: session.host().revision().get(),
            }))
        })
    }

    fn undo_worksheet_entry(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        use crate::events::UndoChange;
        no_args(call)?;
        self.with_write(|session| {
            let metadata = self.metadata()?;
            self.validate(target, &metadata)?;
            if self.runtime().app.custom_undo.borrow_mut().take().is_some() {
                return Ok(AutoValue::Empty);
            }
            let edits = match session.take_worksheet_change_undo() {
                UndoChange::Restore(edits) => edits,
                UndoChange::Unavailable => {
                    return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
                }
                UndoChange::Unsupported => {
                    return Err(AutoError::not_modelled(
                        "Application.Undo outside a single grid entry's Change with events suspended",
                        "dc-gigu3",
                    ));
                }
            };
            let receipt = session.execute(SessionCommand::Edit { edits });
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(
                    format!("Application.Undo: {error}"), "dc-zz1mw",
                ));
            }
            let result = Self::settle(session, receipt.recalc, call);
            self.context_changed(session);
            result.map(|()| AutoValue::Empty)
        })
    }

    pub(super) fn with_write(&self, mut call: impl FnMut(&mut HostSession) -> Reply) -> Reply {
        self.write_with(&mut call)
    }

    /// One function for all callers of [`Self::with_write`]: a copy for each of them made the browser's worker program
    /// 2 MB larger.
    fn write_with(&self, call: &mut dyn FnMut(&mut HostSession) -> Reply) -> Reply {
        // Every edit inside is a program's: protection's UserInterfaceOnly lets it through (dc-l74t0).
        let runtime = self.runtime();
        let mut call = move |session: &mut HostSession| {
            let registered = runtime.app.custom_undo_id();
            let from_undo = runtime.app.invoking_undo.get();
            let before = (registered.is_some() || from_undo).then(|| session.host().skin_stamp());
            let previous = std::mem::replace(&mut session.host.editor, crate::Editor::Program);
            session.program_edited = true;
            let axis_edits = session.host().axis_edit_count();
            let reply = call(session);
            session.host.editor = previous;
            if session.host().axis_edit_count() != axis_edits {
                session.tell_cells_moved();
            }
            if let Some(before) = before {
                let after = session.host().skin_stamp();
                if (before.model != after.model || before.view != after.view)
                    && (from_undo || runtime.app.take_undo_if_current(registered))
                {
                    session.discard_undo_history();
                }
            }
            reply
        };
        if let Some(reply) = self.host.with_invocation(&mut |_| {
            Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ))
        }) {
            return reply;
        }
        if let Some(reply) = event_loan(self, |loan| {
            loan.write(&mut |session| {
                self.context_changed(session);
                call(session)
            })
        }) {
            return reply;
        }
        self.host.with_session_mut(&mut |session| {
            self.context_changed(session);
            call(session)
        })
    }

    fn put_value(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.mutate_values(target, call, |session, range| {
            if call.args.is_empty() || call.args.len() > 2 {
                return Err(geometry::bad_count());
            }
            // 10 is xlRangeValueDefault.
            if call.args.len() == 2
                && !matches!(call.arg(0), AutoValue::Missing | AutoValue::Empty | AutoValue::I4(10))
            {
                return Err(AutoError::not_modelled(
                    "Range.Value RangeValueDataType put",
                    "dc-1nbp.6",
                ));
            }
            self.write_range(session, range, call.args.last(), RangeValueMode::Value)
        })?;
        self.wrap_lines(target, call)
    }
    /// A text of several lines wraps its cell when a macro enters it (Excel 16.0.20729).
    fn wrap_lines(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let broken = |value: &AutoValue| matches!(value, AutoValue::Text(text) if text.to_string_lossy().contains('\n'));
        if call.args.last().is_some_and(broken) {
            self.invoke_named(target, "WrapText", InvokeKind::Put, &[AutoValue::Bool(true)])?;
        }
        Ok(AutoValue::Empty)
    }
    fn put_value2(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.mutate_values(target, call, |session, range| {
            if call.args.len() != 1 {
                return Err(geometry::bad_count());
            }
            self.write_range(session, range, call.args.last(), RangeValueMode::Value2)
        })?;
        self.wrap_lines(target, call)
    }
    /// `Range.CopyFromRecordset(Data, MaxRows, MaxColumns)`. The caller that knows the recordset reads it and passes
    /// what its `GetRows` answers: an array whose first dimension is the fields and whose second is the records. They
    /// go to the sheet from the range's first cell, a record in each row, and a Null leaves its cell empty.
    fn copy_from_recordset(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let most = |index| match super::range_edits::optional_number(call.arg(index), i64::from(u32::MAX)) {
            Ok(most) if most >= 0 => Ok(u32::try_from(most).unwrap_or(u32::MAX)),
            Ok(_) => Err(AutoError::excel(1004, "Application-defined or object-defined error")),
            Err(error) => Err(error),
        };
        let (most_rows, most_columns) = (most(1)?, most(2)?);
        let data = match call.arg(0) {
            AutoValue::Array(data) => data,
            // No record is left to copy.
            AutoValue::Empty => return Ok(AutoValue::I4(0)),
            _ => return Err(AutoError::not_modelled("Range.CopyFromRecordset of this object", OWNER)),
        };
        let (fields, records) = data.grid_size();
        let copied = std::cell::Cell::new(0);
        let block = |reference: &ReferenceLike| -> Result<Option<(ReferenceLike, AutoValue)>, AutoError> {
            let first = reference.areas()[0].first();
            let rows = records.min(most_rows).min(calc_value::MAX_ROWS - first.row() + 1);
            let columns = fields.min(most_columns).min(calc_value::MAX_COLUMNS - first.column() + 1);
            copied.set(rows);
            if rows == 0 || columns == 0 {
                return Ok(None);
            }
            let last = CellKey::new(first.sheet(), first.row() + rows - 1, first.column() + columns - 1).expect("on the sheet");
            let mut values = Vec::with_capacity(rows as usize * columns as usize);
            for record in 0..rows as usize {
                for field in 0..columns as usize {
                    values.push(match &data.values[field * records as usize + record] {
                        AutoValue::Null => AutoValue::Empty,
                        // Excel keeps the General format of the cell, unlike for a Currency given to `Value`.
                        AutoValue::Currency(units) => AutoValue::R8(*units as f64 / 10_000.0),
                        value => value.clone(),
                    });
                }
            }
            let area = GridArea::new(first, last).expect("one sheet");
            let array = calc_object_model::AutoArray::matrix(rows, columns, (1, 1), values);
            let to = ReferenceLike::from_areas(vec![area]).expect("one area");
            Ok(Some((to, AutoValue::Array(Box::new(array)))))
        };
        self.mutate_pre(
            target,
            call,
            OWNER,
            |session, reference| {
                let Some((to, values)) = block(reference.ok_or_else(geometry::type_mismatch)?)? else {
                    return Ok(PreWrite::Done);
                };
                match self.prepare_value_write(session, target, &to, Some(&values))? {
                    PreWrite::Same => Ok(PreWrite::Replace(to)),
                    other => Ok(other),
                }
            },
            |session, reference| {
                let (_, values) = block(&reference.clone().ok_or_else(geometry::type_mismatch)?)?.ok_or_else(geometry::type_mismatch)?;
                self.write_range(session, reference.ok_or_else(geometry::type_mismatch)?, Some(&values), RangeValueMode::Records)
            },
        )?;
        Ok(AutoValue::I4(copied.get() as i32))
    }
    fn put_default(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_indexed(target, call, true)
    }
    fn put_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.put_indexed(target, call, false)
    }
    fn put_indexed(&self, target: &ObjectRef, call: &Call<'_>, allow_bare: bool) -> Reply {
        let axis = match &target.key {
            ObjectKey::RangeView { axis, .. } => *axis,
            _ => RangeAxis::Cells,
        };
        let resolve_target = |range: &ReferenceLike| -> Result<ReferenceLike, AutoError> {
            match call.args.as_slice() {
                [_] if allow_bare => Ok(range.clone()),
                [row, _] if allow_bare && row.is_missing() => Ok(range.clone()),
                [row, _] if !row.is_missing() => {
                    geometry::item(range, axis, row, &AutoValue::Missing)
                }
                [row, col, _] if allow_bare && row.is_missing() && col.is_missing() => {
                    Ok(range.clone())
                }
                [row, col, _] if !row.is_missing() => geometry::item(range, axis, row, col),
                _ => Err(geometry::bad_count()),
            }
        };
        self.mutate_pre(
            target,
            call,
            OWNER,
            |session, reference| {
                let reference = reference.ok_or_else(geometry::type_mismatch)?;
                let indexed = resolve_target(reference)?;
                // Refused before the table pre-step can unlist a table or rename its columns.
                match self.prepare_value_write(session, target, &indexed, call.args.last())? {
                    PreWrite::Same => Ok(PreWrite::Replace(indexed)),
                    other => Ok(other),
                }
            },
            |session, reference| {
                self.write_range(
                    session,
                    reference.ok_or_else(geometry::type_mismatch)?,
                    call.args.last(),
                    RangeValueMode::Value,
                )
            },
        )
    }
    /// Expand only the write destination. Reads and addresses still see the active sheet.
    /// The one command below checks protection on every member and prepares one batch of edits.
    fn prepare_value_write(
        &self,
        session: &mut HostSession,
        target: &ObjectRef,
        reference: &ReferenceLike,
        value: Option<&AutoValue>,
    ) -> Result<PreWrite, AutoError> {
        if let ObjectKey::RangeView { selection_window: Some(number), .. } = target.key {
            let workbook = self.workbook_identity()?;
            let id = crate::runtime::window_table::WindowId { workbook, number };
            let runtime = self.runtime();
            if !runtime.windows.exists(id) {
                return Err(AutoError::Disconnected);
            }
            let model = session.host().model();
            let cell = runtime.windows.selection_cell(id);
            let sheets = cell.borrow().selected_tabs(reference.sheet(), model);
            if sheets.len() > 1 {
                let mut areas = Vec::new();
                for sheet in sheets {
                    let at = |key: CellKey| CellKey::new(sheet, key.row(), key.column()).expect("valid worksheet address");
                    for area in reference.areas() {
                        let area = GridArea::new(at(area.first()), at(area.last())).expect("one sheet");
                        self.guard_area(session, area)?;
                        // Never unlist a table or rename headers on just one member before
                        // discovering a refusal on another sheet.
                        if model.definitions().tables().iter().any(|t| t.area.intersection(area).is_some()) {
                            return Err(AutoError::not_modelled("Grouped selection touching a table", "dc-xf7g3"));
                        }
                        areas.push(area);
                    }
                }
                return Ok(PreWrite::Replace(ReferenceLike::three_d(areas).expect("nonempty selection")));
            }
        }
        self.guard_locked(session, reference)?;
        Self::table_pre_step(session, reference, value)
    }

    /// A value write: a table the target touches is first brought to what Excel does (dc-piw0.10 Q13):
    /// a write over a whole table range deletes the table, a write over header cells renames the columns
    /// (made unique) and leaves the cells below to the ordinary write.
    fn mutate_values(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        mut intent: impl FnMut(&HostSession, ReferenceLike) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_pre(
            target,
            call,
            OWNER,
            |session, reference| match reference {
                Some(reference) => {
                    // Refused before the table pre-step can unlist a table or rename its columns.
                    self.prepare_value_write(session, target, reference, call.args.last())
                }
                None => Ok(PreWrite::Same),
            },
            |session, reference| intent(session, reference.ok_or_else(geometry::type_mismatch)?),
        )
    }
    fn dispatch_table(session: &mut HostSession, change: TableChange) -> Result<(), AutoError> {
        let revision = session.host().revision().get();
        let receipt = session.execute(SessionCommand::Command(WorkbookCommand::Table { revision, change }),
        );
        match receipt.error {
            Some(error) => Err(AutoError::not_modelled(
                format!("Range.Value over a table: {error:?}"),
                OWNER,
            )),
            None => Ok(()),
        }
    }
    fn table_pre_step(
        session: &mut HostSession,
        reference: &ReferenceLike,
        value: Option<&AutoValue>,
    ) -> Result<PreWrite, AutoError> {
        if value.is_none_or(|v| matches!(v, AutoValue::Empty)) || reference.area_count() != 1 {
            return Ok(PreWrite::Same);
        }
        let area = reference.areas()[0];
        let Some(table) = session
            .host()
            .model()
            .definitions()
            .tables()
            .iter()
            .find(|t| t.sheet == area.sheet() && t.area.intersection(area).is_some())
            .cloned()
        else {
            return Ok(PreWrite::Same);
        };
        if table.area == area {
            Self::dispatch_table(session, TableChange::Unlist { part: table.part })?;
            return Ok(PreWrite::Same);
        }
        let header = table.area.first().row();
        if table.header_rows == 0 || area.first().row() > header || area.last().row() < header {
            return Ok(PreWrite::Same);
        }
        let value = value.unwrap();
        let array = match value {
            AutoValue::Array(a) => Some(a),
            _ => None,
        };
        let header_only = area.first().row() == area.last().row();
        if array.is_some() && !header_only {
            return Err(AutoError::not_modelled(
                "Range.Value array over a table header and body",
                OWNER,
            ));
        }
        let from = area.first().column().max(table.area.first().column());
        let to = area.last().column().min(table.area.last().column());
        let mut columns = table.columns.clone();
        for column in from..=to {
            let at = (column - table.area.first().column()) as usize;
            let element = match array {
                Some(a) => a
                    .values
                    .get((column - area.first().column()) as usize)
                    .ok_or_else(geometry::type_mismatch)?,
                None => value,
            };
            let mut name = match element {
                AutoValue::Text(_) => element.as_text().ok_or_else(geometry::type_mismatch)?,
                AutoValue::R8(v) => v.to_string(),
                AutoValue::I4(v) => v.to_string(),
                AutoValue::I2(v) => v.to_string(),
                AutoValue::Bool(v) => if *v { "TRUE" } else { "FALSE" }.into(),
                _ => {
                    return Err(AutoError::not_modelled(
                        "Range.Value into a table header of this type",
                        OWNER,
                    ));
                }
            };
            let mut renamed = Vec::new();
            if name.is_empty() {
                let others: Vec<String> =
                    columns.iter().enumerate().filter(|(index, _)| *index != at).map(|(_, held)| held.clone()).collect();
                name = calc_doc_model::free_column_name(&others);
            } else {
                // A column on the right that has the name gets another first.
                let (own, right) = calc_doc_model::typed_header(&columns, at, &name);
                renamed.extend(right);
                name = own;
            }
            renamed.push((at, name));
            for (index, name) in renamed {
                if name != columns[index] {
                    Self::dispatch_table(
                        session,
                        TableChange::RenameColumn {
                            part: table.part.clone(),
                            column: table.area.first().column() + index as u32,
                            name: name.clone(),
                        },
                    )?;
                    columns[index] = name;
                }
            }
        }
        if area.last().row() == header {
            return Ok(PreWrite::Done);
        }
        let rest = GridArea::new(
            CellKey::new(area.sheet(), header + 1, area.first().column())
                .map_err(|_| geometry::type_mismatch())?,
            area.last(),
        )
        .map_err(|_| geometry::type_mismatch())?;
        Ok(PreWrite::Replace(
            ReferenceLike::from_areas(vec![rest]).map_err(|_| geometry::type_mismatch())?,
        ))
    }
    fn clear_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        // A table that is cleared whole goes. Of another one that is cleared in part, the headings get their usual names.
        let (mut headings, mut alone, mut contents) = (false, false, false);
        self.with_range(target, |access, _, range, _| {
            if let Access::Session(session, _) = access {
                // The open cells of a protected sheet keep their formats (Excel 16.0.20729).
                contents = Self::protects_from_macros(session, range.sheet())
                    && session.host().protection_refuses_for(range.sheet(), crate::Editor::Program, crate::ProtectedEdit::Format).unwrap_or(true);
                alone = range.areas().iter().all(|area| {
                    Self::tables_of(session, range.sheet()).iter().any(|table| table.header_rows > 0 && header_row(table).intersection(*area) == Some(*area))
                });
                headings = Self::tables_of(session, range.sheet()).iter().any(|table| {
                    table.header_rows > 0 && !range.areas().iter().any(|area| area.intersection(table.area) == Some(table.area))
                        && range.areas().iter().any(|area| area.intersection(header_row(table)).is_some())
                });
            }
            Ok(AutoValue::Empty)
        })?;
        if contents {
            return self.clear_contents(target, call);
        }
        if headings {
            self.clear_contents(target, call)?;
            if alone {
                return Ok(AutoValue::Bool(true));
            }
        }
        self.clear_sparklines(target)?;
        self.mutate_pre(target, call, OWNER, |session, reference| {
            let range = reference.ok_or_else(geometry::type_mismatch)?;
            self.guard_locked(session, range)?;
            for table in Self::tables_of(session, range.sheet()) {
                if range.areas().iter().any(|area| area.intersection(table.area) == Some(table.area)) {
                    Self::dispatch_table(session, TableChange::Unlist { part: table.part.clone() })?;
                }
            }
            // A filtered list that is cleared whole loses its filter, and its rows show again (Excel 16.0.20729).
            let filtered = session.host().model().definitions().auto_filter(range.sheet()).map(|filter| filter.area);
            if filtered.is_some_and(|held| range.areas().iter().any(|area| area.intersection(held) == Some(held))) {
                let change = WorkbookCommand::AutoFilter { sheet: range.sheet(), revision: session.host().revision().get(), change: crate::FilterChange::Remove };
                if let Some(error) = session.execute(SessionCommand::Command(change)).error {
                    return Err(AutoError::not_modelled(format!("Range.Clear: {error}"), OWNER));
                }
            }
            Ok(PreWrite::Same)
        }, |session, reference| {
            let range = reference.ok_or_else(geometry::type_mismatch)?;
            let host = session.host();
            let areas = range.areas();
            if areas
                .iter()
                .any(|area| clear_has_attached_features(host, *area))
            {
                return Err(AutoError::not_modelled(
                    "Range.Clear with attached cell features",
                    OWNER,
                ));
            }
            check_clear_merges(host, &range)?;
            let refuse = |why: String| AutoError::not_modelled(format!("Range.Clear: {why}"), OWNER);
            let mut edits = crate::prepare_clear(host, &range, crate::ClearWhat::All).map_err(refuse)?;
            let kept: Vec<_> = Self::tables_of(session, range.sheet()).iter().filter(|table| table.header_rows > 0).map(header_row).collect();
            if !kept.is_empty() {
                edits = edits.into_iter().flat_map(|edit| match edit {
                    CellEdit::Clear { area } => super::formatting::subtract_areas(&[area], &kept).into_iter()
                        .map(|area| CellEdit::Clear { area }).collect(),
                    edit => vec![edit],
                }).collect();
            }
            Ok(SessionCommand::Edit { edits })
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// `Clear` takes the sparklines of the range along; `ClearContents` and `ClearFormats` leave them.
    fn clear_sparklines(&self, target: &ObjectRef) -> Result<(), AutoError> {
        let mut held = false;
        self.with_range(target, |access, _, range, _| {
            if let Access::Session(session, _) = access {
                let (host, sheet) = (session.host(), range.sheet());
                held = host.model().definitions().sparklines(sheet).iter().flat_map(|group| &group.sparklines).any(|spark| {
                    host.sparkline_cell(sheet, &spark.cell).is_some_and(|at| range.areas().iter().any(|area| area.contains(at)))
                });
            }
            Ok(AutoValue::Empty)
        })?;
        if held && let AutoValue::Object(groups) = self.invoke_named(target, "SparklineGroups", InvokeKind::Get, &[])? {
            self.invoke_named(&groups, "Clear", InvokeKind::Method, &[])?;
        }
        Ok(())
    }

    fn clear_comments(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let refuse = |why| AutoError::not_modelled(format!("Range.ClearComments: {why}"), OWNER);
        self.mutate_pre(
            target,
            call,
            OWNER,
            |session, reference| {
                let range = reference.ok_or_else(geometry::type_mismatch)?;
                let Some(range) = &super::range_edits::open_notes(session.host(), range) else { return Ok(PreWrite::Done) };
                let edits = crate::review::prepare_clear_legacy_notes(session.host(), range)
                    .map_err(refuse)?;
                if !edits.is_empty()
                    && let Some(error) = session.execute(SessionCommand::Edit { edits }).error
                {
                    return Err(refuse(error.to_string()));
                }
                Ok(PreWrite::Done)
            },
            |_, _| Err(geometry::type_mismatch()),
        )
    }

    fn clear_contents(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        // The contents of a whole sheet take its tables along (Excel 16.0.20729: `Cells.ClearContents`).
        let mut tables = false;
        self.with_range(target, |access, _, range, _| {
            if let Access::Session(session, _) = access {
                let whole = calc_value::GridArea::full_sheet(range.sheet());
                tables = range.areas().contains(&whole) && !Self::tables_of(session, range.sheet()).is_empty();
            }
            Ok(AutoValue::Empty)
        })?;
        if tables {
            return self.mutate_pre(target, call, OWNER, |session, reference| {
                let range = reference.ok_or_else(geometry::type_mismatch)?;
                self.guard_locked(session, range)?;
                for table in Self::tables_of(session, range.sheet()) {
                    Self::dispatch_table(session, TableChange::Unlist { part: table.part.clone() })?;
                }
                Ok(PreWrite::Same)
            }, |session, reference| {
                let range = reference.ok_or_else(geometry::type_mismatch)?;
                self.write_range(session, range, None, RangeValueMode::Value)
            });
        }
        self.mutate_areas(target, call, |session, range| {
            if call.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            if !call.arg(0).is_missing() {
                return Err(AutoError::not_modelled(
                    "Range.ClearContents RemoveControls",
                    "dc-1nbp.6",
                ));
            }
            check_clear_merges(session.host(), &range)?;
            self.write_range(session, range, None, RangeValueMode::Value)
        })
    }
    /// Clear every area of the range in one committed edit.
    pub(super) fn mutate_areas(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        intent: impl FnMut(&HostSession, ReferenceLike) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_areas_with_owner(target, call, OWNER, intent)
    }
    pub(super) fn mutate_areas_with_owner(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: &'static str,
        mut intent: impl FnMut(&HostSession, ReferenceLike) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_pre(
            target,
            call,
            owner,
            |_, _| Ok(PreWrite::Same),
            |session, reference| {
                let reference = reference.ok_or_else(geometry::type_mismatch)?;
                self.guard_locked(session, &reference)?;
                intent(session, reference)
            },
        )
    }
    pub(super) fn mutate_range(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        intent: impl FnMut(&HostSession, ReferenceLike) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_range_with_owner(target, call, OWNER, intent)
    }
    pub(super) fn mutate_range_with_owner(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: &'static str,
        mut intent: impl FnMut(&HostSession, ReferenceLike) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_pre(
            target,
            call,
            owner,
            |_, _| Ok(PreWrite::Same),
            |session, reference| {
                let range = reference.ok_or_else(geometry::type_mismatch)?;
                self.guard_locked(session, &range)?;
                if range.area_count() != 1 {
                    return Err(AutoError::not_modelled(
                        format!("{} multi-area write", call.label()),
                        "dc-1nbp.6",
                    ));
                }
                intent(session, range)
            },
        )
    }
    /// The areas of a range of several, for a write that Excel does to each of them. `None` for one area.
    pub(super) fn several_areas(&self, target: &ObjectRef) -> Result<Option<Vec<ObjectRef>>, AutoError> {
        let mut count = 0;
        self.with_range(target, |_, _, range, _| {
            count = range.area_count();
            Ok(AutoValue::Empty)
        })?;
        if count < 2 {
            return Ok(None);
        }
        let AutoValue::Object(areas) = self.invoke_named(target, "Areas", InvokeKind::Get, &[])? else {
            return Err(geometry::type_mismatch());
        };
        let area = |number: usize| match self.invoke_named(&areas, "Item", InvokeKind::Get, &[AutoValue::I4(number as i32)])? {
            AutoValue::Object(area) => Ok(area),
            _ => Err(geometry::type_mismatch()),
        };
        (1..=count).map(area).collect::<Result<_, _>>().map(Some)
    }
    /// A one-area write whose protection rule is not the locked-cells one: `guard` answers it (dc-irelq).
    pub(super) fn mutate_range_guarded(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: &'static str,
        guard: impl Fn(&HostSession, GridArea) -> Result<(), AutoError>,
        mut intent: impl FnMut(&HostSession, ReferenceLike) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_pre(
            target,
            call,
            owner,
            |_, _| Ok(PreWrite::Same),
            |session, reference| {
                let range = reference.ok_or_else(geometry::type_mismatch)?;
                for area in range.areas() {
                    guard(session, *area)?;
                }
                if range.area_count() != 1 {
                    return Err(AutoError::not_modelled(
                        format!("{} multi-area write", call.label()),
                        "dc-1nbp.6",
                    ));
                }
                intent(session, range)
            },
        )
    }
    /// [`Self::mutate_range_with_owner`] for a cell format: protection asks AllowFormattingCells, not whether the
    /// cells are locked (dc-g4sfl, ww24/b case 1).
    pub(super) fn mutate_format_areas(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: &'static str,
        intent: impl FnMut(&HostSession, ReferenceLike) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_areas_guarded(
            target,
            call,
            owner,
            |session, area| {
                self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Format, || {
                    super::protection::property_refusal(call)
                })
            },
            intent,
        )
    }
    /// A write to every area of the range, none of whose cells may be locked on a protected sheet.
    pub(super) fn mutate_locked_areas(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        mut intent: impl FnMut(&HostSession, ReferenceLike) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_pre(target, call, OWNER, |_, _| Ok(PreWrite::Same), |session, reference| {
            let range = reference.ok_or_else(geometry::type_mismatch)?;
            self.guard_locked(session, &range)?;
            intent(session, range)
        })
    }
    /// A write to every area of the range whose protection rule `guard` answers.
    pub(super) fn mutate_areas_guarded(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: &'static str,
        guard: impl Fn(&HostSession, GridArea) -> Result<(), AutoError>,
        mut intent: impl FnMut(&HostSession, ReferenceLike) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_pre(
            target,
            call,
            owner,
            |_, _| Ok(PreWrite::Same),
            |session, reference| {
                let reference = reference.ok_or_else(geometry::type_mismatch)?;
                for area in reference.areas() {
                    guard(session, *area)?;
                }
                intent(session, reference)
            },
        )
    }
    pub(super) fn write_range(
        &self,
        session: &HostSession,
        reference: ReferenceLike,
        value: Option<&AutoValue>,
        mode: RangeValueMode,
    ) -> Result<SessionCommand, AutoError> {
        self.guard_locked(session, &reference)?;
        let range = &reference;
        let areas = range.areas();
        if value.is_none() || matches!(value, Some(AutoValue::Empty)) {
            return Ok(SessionCommand::Edit {
                edits: areas.iter().map(|&area| CellEdit::Clear { area }).collect(),
            });
        }
        let value = value.unwrap();
        let array = match value {
            AutoValue::Array(a) => Some(a),
            _ => None,
        };
        if areas
            .iter()
            .map(|area| u64::from(area.cell_count()))
            .sum::<u64>()
            > 1_048_576
        {
            return Err(AutoError::not_modelled(
                "Range.Value write materialization limit",
                OWNER,
            ));
        }
        let multi_area = areas.len() > 1;
        let origin = areas[0].first();
        let (rows, columns) = array.map_or((1, 1), |a| a.grid_size());
        let one_dimension = array.is_some_and(|a| matches!(a.shape, calc_object_model::AutoArrayShape::Vector { .. }));
        if let Some(a) = array {
            if u64::from(rows) * u64::from(columns) != a.values.len() as u64 {
                return Err(geometry::type_mismatch());
            }
            if multi_area
                && session
                    .host()
                    .model()
                    .definitions()
                    .tables()
                    .iter()
                    .any(|table| {
                        areas
                            .iter()
                            .any(|area| table.area.intersection(*area).is_some())
                    })
            {
                return Err(AutoError::not_modelled(
                    "Range.Value array into multiple areas touching a table (E11)",
                    "dc-1nbp.6",
                ));
            }
        }
        // Convert every element before the first mutation: a refused element
        // cannot leave a partially written rectangle or emit an event.
        let environment = session.host().entry_environment();
        let date_system = match mode {
            RangeValueMode::Value | RangeValueMode::Records => Some(environment.date_system),
            RangeValueMode::Value2 => None,
        };
        let convert = |value| put_value(value, date_system);
        let values = if let Some(a) = array {
            a.values.iter().map(convert).collect::<Result<Vec<_>, _>>()?
        } else {
            vec![convert(value)?]
        };
        let mut edits = Vec::new();
        // Where areas overlap the later area's value stands (ww7), so a cell's edit is replaced.
        let mut placed: HashMap<CellKey, usize> = HashMap::new();
        // What asks its cell for a number format: a text or a date.
        let mut formatted = BTreeMap::new();
        let not_reached = Put::Input(Some(CellInput::Error(WorksheetErrorCode::NA)));
        for (index, area) in areas.iter().enumerate() {
            for row in 0..area.row_count() {
                for column in 0..area.column_count() {
                    let at = CellKey::new(
                        area.sheet(),
                        area.first().row() + row,
                        area.first().column() + column,
                    )
                    .unwrap();
                    let laid = super::formula::laid(rows, columns, one_dimension, index, row, column);
                    let value = laid.map_or(&not_reached, |[(row, column), _]| &values[(row * columns + column) as usize]);
                    // The cell that a formula was written for: of an array, the first with that element.
                    let origin = match laid {
                        Some([_, (row, column)]) if array.is_some() => {
                            CellKey::new(area.sheet(), area.first().row() + row, area.first().column() + column).unwrap()
                        }
                        _ => origin,
                    };
                    let (input, format) = match value {
                        Put::Input(input) => (input.clone(), None),
                        Put::Text(text) if mode == RangeValueMode::Records => {
                            let text = calc_doc_model::CellText::new(text.clone()).ok_or_else(geometry::type_mismatch)?;
                            (Some(CellInput::Text(text)), None)
                        }
                        Put::Text(text) => {
                            let (input, format) =
                                text_put(text, session.host().number_format(at), &environment, session.host().model(), origin)?;
                            (input, format.map(|format| (text.to_string_lossy(), format)))
                        }
                        Put::Date { raw, serial } => {
                            let (input, code) =
                                date_cell_input(*raw, *serial, session.host().number_format(at))?;
                            (input, code.map(|code| (String::new(), calc_fml::EntryFormat::Code(code))))
                        }
                        Put::Currency(units) => {
                            let (input, format) = currency_cell_input(
                                *units,
                                session.host().number_format(at),
                                environment.profile.as_ref(),
                            )?;
                            (Some(input), format.map(|format| (String::new(), format)))
                        }
                    };
                    formatted.remove(&at);
                    // An apostrophe is remembered, and forgotten when another entry replaces the text.
                    let format = format.or_else(|| match value {
                        Put::Text(text) if mode != RangeValueMode::Records => {
                            Some((text.to_string_lossy(), calc_fml::EntryFormat::General))
                        }
                        _ => session.host().quote_prefix(at).then(|| (String::new(), calc_fml::EntryFormat::General)),
                    });
                    if let (Some(input), Some((text, format))) = (&input, format) {
                        let edits = vec![CellEdit::Set { at, input: input.clone() }];
                        formatted.insert(at, crate::TypedEntry { text, format, edits, route: crate::EntryRoute::Entered });
                    }
                    let edit = match input {
                        // A formula is entered as Range.Formula enters it: it takes one value where it could give
                        // several, and what stands in more cells than one is relative to the first of them.
                        Some(CellInput::Formula(formula)) => {
                            let formula = calc_doc_model::FormulaText::with_form(formula.text().clone(), calc_doc_model::FormulaForm::Legacy)
                                .expect("a formula has a text");
                            let formula = if at == origin {
                                formula
                            } else {
                                calc_engine::relocate_formula(session.host().model(), &formula, origin, at)
                                    .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))?
                            };
                            CellEdit::Set { at, input: CellInput::Formula(formula) }
                        }
                        Some(input) => CellEdit::Set { at, input },
                        None => CellEdit::Clear {
                            area: GridArea::cell(at),
                        },
                    };
                    match multi_area.then(|| placed.insert(at, edits.len())).flatten() {
                        Some(index) => {
                            placed.insert(at, index);
                            edits[index] = edit;
                        }
                        None => edits.push(edit),
                    }
                }
            }
        }
        if !formatted.is_empty() {
            let formatted = formatted.into_values().collect::<Vec<_>>();
            let mut formats = session.prepare_entry_formats(&formatted).map_err(|error| {
                AutoError::not_modelled(format!("Range.Value number format: {error}"), "dc-1nbp.6")
            })?;
            formats.append(&mut edits);
            edits = formats;
        }
        Ok(match crate::tables::entered_area(areas.iter().copied()) {
            Some(entered) if mode != RangeValueMode::Records => SessionCommand::EnterValues { edits, entered },
            _ => SessionCommand::Edit { edits },
        })
    }
    /// `Application.Calculate`, `CalculateFull` and `CalculateFullRebuild` act on every open workbook (Excel
    /// 16.0.20625, ww22: with the active workbook clean and another dirty, Calculate refreshed the dirty one and raised
    /// its SheetCalculate only; the Full forms raised it in both). The caller's workbook first, then the others.
    fn calculate_all(&self, kind: AppCalculate, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.calculate_here(kind)?;
        for runner in self.other_runners()? {
            runner.calculate(kind)?;
        }
        Ok(AutoValue::Empty)
    }
    /// This workbook's share of an `Application.Calculate*` call.
    pub fn calculate_here(&self, kind: AppCalculate) -> Result<(), AutoError> {
        self.with_write(|session| {
            let endings = session.host.calculation_endings;
            // Excel has calculated an opened workbook before its caller can ask for a full calculation, which is then a
            // second one: a loop goes on from what the first left. One that waits or fails is taken over, as before.
            if kind != AppCalculate::Dirty {
                while session.has_pending_calculation()
                    && matches!(session.advance_calculation(), HostProgress::Calculating { .. } | HostProgress::Published(_))
                {}
            }
            let intent = match kind {
                AppCalculate::Dirty => SessionCommand::Recalculate,
                AppCalculate::Full => SessionCommand::Calculate {
                    scope: crate::CalcScope::Workbook,
                    selection: crate::EvalSelection::ForceAll,
                },
                AppCalculate::Rebuild => SessionCommand::Rebuild,
            };
            let receipt = session.execute(intent);
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(
                    format!("Application.Calculate: {error}"),
                    OWNER,
                ));
            }
            Self::settle_as(session, receipt.recalc, "Application.Calculate")?;
            if matches!(kind, AppCalculate::Dirty) {
                session.host.calculation_endings = endings;
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
        .map(|_| ())
    }
    /// Calculate this workbook as `processor` to the end.
    pub(super) fn settle_processor(&self, processor: calc_func::Processor) -> Result<(), AutoError> {
        let mode = processor.numeric_mode().map_err(|why| AutoError::excel(1004, why.to_string()))?;
        self.settle_setting("Application.DnaCalcProcessor", SessionCommand::SetNumericMode(mode))
    }
    /// Calculate this workbook as `version` of Excel to the end.
    pub(super) fn settle_excel_version(&self, version: calc_func::ExcelVersion) -> Result<(), AutoError> {
        self.settle_setting("Application.DnaCalcExcelVersion", SessionCommand::SetExcelVersion(version))
    }
    /// Give this workbook a setting that calculates it again, to the end.
    pub(super) fn settle_setting(&self, label: &str, setting: SessionCommand) -> Result<(), AutoError> {
        self.with_write(|session| {
            let receipt = session.execute(setting.clone());
            Self::settle_as(session, receipt.recalc, label)?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
        .map(|_| ())
    }
    fn calculate(&self, _target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.calculate_all(AppCalculate::Dirty, call)
    }
    fn calculate_full(&self, _target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.calculate_all(AppCalculate::Full, call)
    }
    fn calculate_rebuild(&self, _target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.calculate_all(AppCalculate::Rebuild, call)
    }
    /// Run a calculation that native add-ins aren't told of ([`crate::CalculationEndings`]).
    /// Where nothing waits for a calculation, macros hear no more of it than Excel's do (16.0.20729, EventQuestions
    /// `calculated`): the automatic mode is the case that was asked.
    fn untold(&self, unheard: crate::events::Unheard, calculate: impl FnOnce() -> Reply) -> Reply {
        let mut endings = Default::default();
        self.with_write(|session| {
            endings = session.host.calculation_endings;
            if session.host().calc_mode() == calc_doc::CalcMode::Automatic {
                session.workbook_events.unheard = unheard;
            }
            Ok(AutoValue::Empty)
        })?;
        let reply = calculate();
        self.with_write(|session| {
            session.workbook_events.unheard = Default::default();
            session.host.calculation_endings = endings;
            Ok(AutoValue::Empty)
        })?;
        reply
    }
    fn calculate_sheet(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.untold(crate::events::Unheard::All, || self.mutate(target, call, |_, _| {
            no_args(call)?;
            let ObjectKey::Worksheet { sheet, .. } = target.key else {
                return Err(geometry::type_mismatch());
            };
            Ok(SessionCommand::Calculate {
                scope: crate::CalcScope::Sheet(sheet),
                selection: crate::EvalSelection::ForceAll,
            })
        }))
    }
    pub(super) fn calculate_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.untold(crate::events::Unheard::Sheets, || self.mutate(target, call, |_, range| {
            no_args(call)?;
            Ok(SessionCommand::CalculateRange {
                areas: range.ok_or_else(geometry::type_mismatch)?.areas().to_vec(),
            })
        }))
    }
    pub(super) fn calculate_row_major(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.untold(crate::events::Unheard::Sheets, || self.with_write(|session| {
            no_args(call)?;
            self.validate(target, &*self.metadata()?)?;
            let (ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. } | ObjectKey::RangeEdge { reference: held, .. }) =
                &target.key
            else {
                return Err(geometry::type_mismatch());
            };
            let range = self.resolve(&mut Access::Session(session, false), held)?;
            session.calculate_row_major(range.areas(), |session, receipt| {
                if let Some(error) = receipt.error {
                    return Err(refused_edit(format!("{}: {error}", call.label()), OWNER));
                }
                Self::settle(session, receipt.recalc, call)
            })?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        }))
    }
    pub(super) fn mutate(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        intent: impl FnMut(&HostSession, Option<ReferenceLike>) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_with_owner(target, call, OWNER, intent)
    }
    pub(super) fn mutate_with_owner(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: &'static str,
        intent: impl FnMut(&HostSession, Option<ReferenceLike>) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_pre(target, call, owner, |_, _| Ok(PreWrite::Same), intent)
    }
    /// Runs a started calculation to its end, as Excel's synchronous automation call does.
    pub(super) fn settle(
        session: &mut HostSession,
        progress: Option<HostProgress>,
        call: &Call<'_>,
    ) -> Result<(), AutoError> {
        Self::settle_as(session, progress, &call.label())
    }
    /// [`Self::settle`] for work no single call started.
    pub(super) fn settle_as(
        session: &mut HostSession,
        mut progress: Option<HostProgress>,
        label: &str,
    ) -> Result<(), AutoError> {
        loop {
            match progress {
                Some(HostProgress::Failed(ref e)) => {
                    return Err(AutoError::not_modelled(
                        format!("{label} calculation failed: {e}"),
                        OWNER,
                    ));
                }
                // Excel holds the caller until the asynchronous functions have returned.
                Some(HostProgress::Waiting { .. }) if session.await_async_returns() => {}
                Some(HostProgress::Waiting { .. } | HostProgress::Cancelled) => {
                    return Err(AutoError::not_modelled(
                        format!("{label} synchronous calculation is unfinished"),
                        OWNER,
                    ));
                }
                _ => {}
            }
            if !session.has_pending_calculation() && !(session.has_unfinished_calculation() && session.await_async_returns()) {
                break;
            }
            progress = Some(session.advance_calculation());
        }
        if session.has_unfinished_calculation() {
            return Err(AutoError::not_modelled(
                format!("{label} synchronous calculation is unfinished"),
                OWNER,
            ));
        }
        Ok(())
    }
    pub(super) fn mutate_pre(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: &'static str,
        mut pre: impl FnMut(&mut HostSession, Option<&ReferenceLike>) -> Result<PreWrite, AutoError>,
        mut intent: impl FnMut(&HostSession, Option<ReferenceLike>) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        self.mutate_with(target, call, owner, &mut pre, &mut intent)
    }
    fn mutate_with(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        owner: &'static str,
        pre: &mut dyn FnMut(&mut HostSession, Option<&ReferenceLike>) -> Result<PreWrite, AutoError>,
        intent: &mut dyn FnMut(&HostSession, Option<ReferenceLike>) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        let alerts = self.runtime().display_alerts();
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let reference = match &target.key {
                ObjectKey::Range(held)
                | ObjectKey::RangeFormat(held)
                | ObjectKey::RangeEdge {
                    reference: held, ..
                }
                | ObjectKey::RangeView {
                    reference: held, ..
                } => Some(self.resolve(&mut Access::Session(session, false), held)?),
                _ => None,
            };
            let base = session.host().revision();
            let prepared = pre(session, reference.as_ref());
            let after_pre = session.host().revision();
            let mut committed_revision = (after_pre != base).then_some(after_pre);
            let result = (|| {
                let (reference, done) = match prepared? {
                    PreWrite::Same => (reference, false),
                    PreWrite::Replace(replacement) => (Some(replacement), false),
                    PreWrite::Done => (reference, true),
                };
                let mut progress = None;
                if !done {
                    let intent = intent(session, reference)?;
                    let receipt = session.execute(intent);
                    if let Some(commit) = receipt.committed.as_ref()
                        && commit.base() != commit.revision()
                    {
                        committed_revision = Some(commit.revision());
                    }
                    // What is so already needs no edit, such as the rows that ShowAllData finds shown.
                    let nothing = matches!(&receipt.error, Some(crate::IntentError::Command(crate::CommandError::NoEdits)));
                    if let Some(error) = receipt.error.filter(|_| !nothing) {
                        let refused = refused_edit(format!("{}: {error}", call.label()), owner);
                        // With alerts off Excel leaves the cells as they are and says nothing (engine case
                        // fuzz-9415acd874e2a886, step 17).
                        let silent = !alerts
                            && matches!(call.member.name.as_str(), "Value" | "Value2" | "Formula" | "Formula2" | "FormulaR1C1" | "Formula2R1C1")
                            && matches!(&refused, AutoError::Excel { description, .. } if description == crate::tables::says::PART_OF_AN_ARRAY);
                        return if silent { Ok(()) } else { Err(refused) };
                    }
                    progress = receipt.recalc;
                }
                Self::settle(session, progress, call)
            })();
            match (result, committed_revision) {
                (Ok(()), _) => {
                    self.context_changed(session);
                    Ok(AutoValue::Empty)
                }
                (Err(cause), Some(revision)) => {
                    self.context_changed(session);
                    Err(AutoError::AfterCommit {
                        revision: revision.get(),
                        cause: Box::new(cause),
                    })
                }
                (Err(cause), None) => Err(cause),
            }
        })
    }
}

fn check_clear_merges(host: &HostState, range: &ReferenceLike) -> Result<(), AutoError> {
    for merged in host.merged_areas(range.sheet()) {
        let mut overlaps = range.areas().iter().filter_map(|area| area.intersection(merged));
        let Some(first) = overlaps.next() else {
            continue;
        };
        if first != merged && !overlaps.any(|area| area == merged) {
            return Err(AutoError::excel(1004, "We can't do that to a merged cell."));
        }
    }
    Ok(())
}

/// Keep clear operations away from worksheet features whose edit is unavailable.
/// The row of a table's headings.
fn header_row(table: &calc_doc_model::Table) -> GridArea {
    let first = table.area.first();
    CellKey::new(first.sheet(), first.row(), table.area.last().column()).ok().and_then(|last| GridArea::new(first, last).ok())
        .unwrap_or(table.area)
}

fn clear_has_attached_features(host: &HostState, area: GridArea) -> bool {
    let sheet = area.sheet();
    let definitions = host.model().definitions();
    let intersects = |other: GridArea| area.intersection(other).is_some();
    let special_sheet_or_import = host.loaded().sheet(sheet).is_some_and(|loaded| {
        let review = loaded.review();
        loaded.is_macro_sheet()
            || loaded.preserved_kind().is_some()
            || review.conditional_extensions
            || !review.unsupported.is_empty()
    });
    // Protection has been met already: Clear needs every cell unlocked, as a value write does (mvf1 protection matrix).
    special_sheet_or_import
        || definitions.sparklines(sheet).iter().flat_map(|group| &group.sparklines).any(|spark| {
            host.sparkline_cell(sheet, &spark.cell).is_some_and(|at| area.contains(at))
        })
}

/// The measured C1 arrays are clipped or padded within the destination.
fn xl_set_edits(area: GridArea, source: &CalcValue) -> Result<Vec<CellEdit>, AutoError> {
    let array = source.as_array();
    let padding = CalcValue::error(WorksheetErrorCode::NA);
    if array.is_some_and(|array| array.shape().rows == 1 && array.shape().cols == 1)
        && area.cell_count() > 1
    {
        return Err(AutoError::not_modelled(
            "xlSet expansion of a 1x1 array",
            XL_SET_OWNER,
        ));
    }
    let mut edits = Vec::with_capacity(area.cell_count() as usize);
    for row in 0..area.row_count() {
        for column in 0..area.column_count() {
            let at = CellKey::new(
                area.sheet(),
                area.first().row() + row,
                area.first().column() + column,
            )
            .expect("cell in valid area");
            let value = array.map_or(source, |array| {
                // An entire source row repeats down, and an entire source column repeats across.
                let row = if array.shape().rows == 1 {
                    0
                } else {
                    row as usize
                };
                let column = if array.shape().cols == 1 {
                    0
                } else {
                    column as usize
                };
                array.get(row, column).unwrap_or(&padding)
            });
            let edit = match value.core_ref() {
                CoreRef::Empty | CoreRef::Missing => CellEdit::Clear {
                    area: GridArea::cell(at),
                },
                CoreRef::Number(_) | CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Error(_) => {
                    let input =
                        crate::copy::value_input(value).ok_or_else(geometry::type_mismatch)?;
                    CellEdit::Set { at, input }
                }
                _ => {
                    return Err(AutoError::not_modelled(
                        "xlSet source operand",
                        XL_SET_OWNER,
                    ));
                }
            };
            edits.push(edit);
        }
    }
    Ok(edits)
}

/// A value of a `Range.Value` or `Value2` put. Text and typed dates look at the destination format.
enum Put {
    Input(Option<CellInput>),
    Text(calc_value::ExcelText),
    Date { raw: f64, serial: FiniteNumber },
    /// A VBA Currency, in its own units of 1/10000.
    Currency(i64),
}

fn put_value(value: &AutoValue, date_system: Option<DateSystem>) -> Result<Put, AutoError> {
    let value = match value {
        AutoValue::Date(raw) => {
            if let Some(date_system) = date_system {
                // Windows cases 13 and 50: date serials convert to the workbook calendar.
                // Numbers between zero and one represent a time in either date system.
                let serial = if date_system == DateSystem::System1904 && *raw >= 1.0 {
                    *raw - 1462.0
                } else {
                    *raw
                };
                if !(0.0..2_958_466.0).contains(raw) || serial < 0.0 {
                    return Err(AutoError::excel(
                        1004,
                        "Application-defined or object-defined error",
                    ));
                }
                return Ok(Put::Date {
                    raw: *raw,
                    serial: put_number(serial)?,
                });
            }
            // Value2 stores the original Date operand as a Double without changing the format.
            if !raw.is_finite() {
                return Err(geometry::type_mismatch());
            }
            CalcValue::number(*raw)
        }
        AutoValue::Currency(units) if date_system.is_some() => return Ok(Put::Currency(*units)),
        // Null empties the cell (Excel 16.0.20729, 28 Dec 2026).
        AutoValue::Null => return Ok(Put::Input(None)),
        // Value2 stores the amount whole and leaves the format (dc-xepkm).
        AutoValue::Currency(units) => CalcValue::number(*units as f64 / 10_000.0),
        _ => worksheet_function::to_calc(value)?,
    };
    Ok(Put::Input(match value.core_ref() {
        CoreRef::Empty => None,
        CoreRef::Number(v) => Some(CellInput::Number(put_number(v)?)),
        CoreRef::Text(v) => {
            if v.utf16_code_units().len() > 32_767 {
                return Err(AutoError::not_modelled(
                    "Range.Value2 text exceeds the cell text limit",
                    OWNER,
                ));
            }
            return Ok(Put::Text(v.clone()));
        }
        CoreRef::Logical(v) => Some(CellInput::Logical(v)),
        CoreRef::Error(v) => Some(CellInput::Error(v)),
        _ => return Err(geometry::type_mismatch()),
    }))
}

fn put_number(value: f64) -> Result<FiniteNumber, AutoError> {
    // Excel cell writes flush negative zero and signed subnormals to positive zero
    // (NUM.SUBNORMAL.CELL-WRITE, NUM.NEGZERO.CELL, dc-0610x).
    let value = if value == 0.0 || value.is_subnormal() { 0.0 } else { value };
    FiniteNumber::new(value).ok_or_else(geometry::type_mismatch)
}

/// A Currency put through `Range.Value` is stored to the cent, and gives a General cell the region's currency
/// format; a cell with a number format keeps it. A text cell takes that format too, and holds the amount as American
/// text whatever the region: `$123.46 ` with its space, `($0.01)` (Excel 16.0.20625, en-ZA and en-US, dc-xepkm).
fn currency_cell_input(
    units: i64,
    format: Option<&str>,
    profile: Option<&crate::FormatProfile>,
) -> Result<(CellInput, Option<calc_fml::EntryFormat>), AutoError> {
    let unmeasured = |what| AutoError::not_modelled(format!("Range.Value Currency {what}"), "dc-xepkm");
    let profile = profile.ok_or_else(|| unmeasured("without a region"))?;
    if profile.currency_decimals != 2 {
        return Err(unmeasured("in a region whose currency has no cents"));
    }
    let cents = (units.unsigned_abs() + 50) / 100;
    let text = format == Some("@");
    let input = if text {
        let mut whole = (cents / 100).to_string();
        for at in (1..whole.len()).rev().filter(|at| (whole.len() - at) % 3 == 0).collect::<Vec<_>>() {
            whole.insert(at, ',');
        }
        let amount = format!("${whole}.{:02}", cents % 100);
        let amount = if units < 0 && cents > 0 { format!("({amount})") } else { format!("{amount} ") };
        let amount = calc_value::ExcelText::from_interop_assignment(&amount);
        CellInput::Text(calc_doc_model::CellText::new(amount).ok_or_else(geometry::type_mismatch)?)
    } else {
        let amount = cents as f64 / 100.0;
        CellInput::Number(put_number(if units < 0 { -amount } else { amount })?)
    };
    if !text && !format.is_none_or(|code| code.eq_ignore_ascii_case("General")) {
        return Ok((input, None));
    }
    if crate::format::regional_currency(profile, true).is_none() {
        return Err(unmeasured("in a cell without a number format, in this region"));
    }
    Ok((input, Some(calc_fml::EntryFormat::PlainCurrency)))
}

fn date_cell_input(
    raw: f64,
    serial: FiniteNumber,
    format: Option<&str>,
) -> Result<(Option<CellInput>, Option<&'static str>), AutoError> {
    if format == Some("@") {
        // Case 50: a whole calendar date assigned to a text cell keeps the date's VBA text.
        if raw < 61.0 || raw.fract() != 0.0 {
            return Err(AutoError::not_modelled(
                "Range.Value time or early date in a text cell",
                "dc-1nbp.6",
            ));
        }
        let (year, month, day) = ymd_from_excel_serial(DateSystem::System1900, raw)
            .ok_or_else(geometry::type_mismatch)?;
        let text = calc_value::ExcelText::from_interop_assignment(&format!("{month}/{day}/{year}"));
        let text = calc_doc_model::CellText::new(text).ok_or_else(geometry::type_mismatch)?;
        return Ok((Some(CellInput::Text(text)), None));
    }
    let automatic_format = if format.is_some_and(|code| code.eq_ignore_ascii_case("General")) {
        let value = serial.get();
        let id = if value < 1.0 {
            19
        } else if value.fract() == 0.0 {
            14
        } else {
            22
        };
        calc_doc_model::builtin_number_format(id)
    } else {
        None
    };
    Ok((Some(CellInput::Number(serial)), automatic_format))
}

/// What a text put through `Range.Value` or `Value2` stores in a cell of number format `format`,
/// and the format it asks of the cell, `None` where the cell keeps its own. Excel 16.0.20625.20108 (ww17 E11,
/// 136 puts, both members alike, `ww17-e11-text-assignment.jsonl`):
/// - a cell formatted as text (`@`) keeps the text, the empty text too; a leading apostrophe is
///   dropped (`'00123` is the text `00123`);
/// - elsewhere the empty text clears the cell, a leading apostrophe makes the rest text (a lone
///   `'` is the empty text), and other text reads as an entry in US English whatever the region
///   ([`crate::entry::us_english`]): `TRUE`, `#N/A`, `=2+3` (a formula), `00123`, `+00123` and ` 23 `
///   (numbers), `1/2` (2 January, and 0.5 in a `0.00` cell), `$5`, `+abc` (text); a lone UTF-16
///   surrogate stays text.
fn text_put(
    text: &calc_value::ExcelText,
    format: Option<&str>,
    environment: &calc_func::locale::CalcEnvironment,
    model: &calc_doc_model::ModelRoot,
    at: CellKey,
) -> Result<(Option<CellInput>, Option<calc_fml::EntryFormat>), AutoError> {
    let cell_text = |units: &[u16]| {
        calc_doc_model::CellText::new(calc_value::ExcelText::from_utf16_code_units(
            units.to_vec(),
        ))
        .map(CellInput::Text)
        .ok_or_else(|| AutoError::not_modelled("Range.Value text assignment (E11)", "dc-1nbp.6"))
    };
    let units = text.utf16_code_units();
    if units.first() == Some(&u16::from(b'\'')) {
        return Ok((Some(cell_text(&units[1..])?), None));
    }
    if format == Some("@") {
        return Ok((Some(cell_text(units)?), None));
    }
    if units.is_empty() {
        return Ok((None, None));
    }
    let Ok(typed) = String::from_utf16(units) else {
        // An unpaired surrogate reads as no number, logical or error.
        if units.first() == Some(&u16::from(b'=')) {
            return Err(AutoError::not_modelled(
                "Range.Value formula text with an unpaired surrogate (E11)",
                "dc-1nbp.6",
            ));
        }
        return Ok((Some(cell_text(units)?), None));
    };
    let environment = crate::entry::us_english(&typed, *environment);
    if let Some(fraction) = crate::entry_format::as_fraction(&typed, format, crate::EntryRoute::Entered)
        && let Ok((input @ Some(CellInput::Number(_)), format)) =
            crate::entry::program_entry(&fraction, &environment)
    {
        return Ok((input, Some(format)));
    }
    // `Value = "=RC[-1]*2"`, as Formula takes it (Excel 16.0.20729).
    let read = crate::entry::program_entry(&typed, &environment).or_else(|refusal| {
        crate::entry::in_r1c1(&typed, model, at, refusal).map(|input| (input, calc_fml::EntryFormat::General))
    });
    match read {
        Ok((input, format)) => Ok((input, Some(format))),
        Err(crate::entry::EntryRefusal::NumberShaped { .. }) => Err(AutoError::not_modelled(
            "Range.Value text that may read as a number, date or formula (E11)",
            "dc-r6b20",
        )),
        Err(refusal) => Err(AutoError::not_modelled(
            format!("Range.Value text Excel's entry would not take: {refusal}"),
            "dc-1nbp.6",
        )),
    }
}

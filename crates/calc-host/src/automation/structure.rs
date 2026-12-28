//! Workbook structure members: Worksheets.Add, Worksheet.Name, Worksheet.Delete, Worksheet.Move
//! (dc-oxh8w.4). Each is one session command (`WorkbookCommand::Sheet`), so undo, recalculation and
//! events are the ones every other Automation write uses.
use super::*;
use crate::{
    CommandError, HostProgress, IntentError, NameEdit, SheetChange, SessionCommand,
    WorkbookCommand,
};
use calc_doc_model::SheetVisibility;
use calc_object_model::ReportItem;

/// xlWorksheet, and xlChart (a chart sheet): the sheet types Sheets.Add makes here.
const XL_WORKSHEET: i64 = -4167;
const XL_CHART: i64 = -4109;
/// The open bead that owns the structural remainders this file refuses.
/// Excel's text where no sheet would be left to show.
const NO_VISIBLE_SHEET: &str = "A workbook must contain at least one visible worksheet. \n\nTo hide, delete, or move the selected \
     sheet(s), you must first insert a new sheet or unhide a sheet that is already hidden.";
const OWNER: &str = "dc-oxh8w.43";

/// What a name refers to, with `sheet` in front of the references that name no worksheet.
pub(super) fn own_sheet(model: &calc_doc_model::ModelRoot, formula: &str, sheet: SheetId) -> String {
    match formula.strip_prefix('=') {
        Some(body) => format!("={}", calc_engine::with_own_sheet(model, body, sheet)),
        None => calc_engine::with_own_sheet(model, formula, sheet),
    }
}

impl WorkbookAutomation {
    pub(super) fn register_structure(handlers: &mut Handlers<Self>) {
        handlers.on("Sheets", "Add", InvokeKind::Method, Self::sheets_add);
        handlers.on("Sheets", "Add2", InvokeKind::Method, Self::sheets_add);
        handlers.on("Sheets", "Move", InvokeKind::Method, Self::sheets_move);
        handlers.on("Sheets", "Delete", InvokeKind::Method, Self::sheets_delete);
        handlers.on(
            "Worksheet",
            "Name",
            InvokeKind::Put,
            Self::worksheet_set_name,
        );
        handlers.on("Worksheet", "Visible", InvokeKind::Get, Self::sheet_visible);
        handlers.on("DialogSheet", "Visible", InvokeKind::Get, Self::sheet_visible);
        handlers.on("Chart", "Visible", InvokeKind::Get, Self::sheet_visible);
        handlers.on("Worksheet", "Visible", InvokeKind::Put, Self::sheet_set_visible);
        handlers.on("Chart", "Visible", InvokeKind::Put, Self::sheet_set_visible);
        handlers.on(
            "Worksheet",
            "Delete",
            InvokeKind::Method,
            Self::worksheet_delete,
        );
        handlers.on(
            "Worksheet",
            "Move",
            InvokeKind::Method,
            Self::worksheet_move,
        );
        handlers.on("Names", "Add", InvokeKind::Method, Self::names_add);
    }

    /// One sheet command, preserving a typed refusal from the host.
    pub(super) fn sheet_command(
        session: &mut HostSession,
        sheet: Option<SheetId>,
        change: SheetChange,
    ) -> Result<Option<HostProgress>, AutoError> {
        let receipt = session.execute(SessionCommand::Command(WorkbookCommand::Sheet { sheet, change }),
        );
        match receipt.error {
            None => Ok(receipt.recalc),
            Some(IntentError::Command(CommandError::NotModelled { what, owner })) => {
                Err(AutoError::not_modelled(what, owner))
            }
            Some(IntentError::Workbook(why)) => Err(AutoError::excel(1004, why)),
            Some(other) => Err(AutoError::excel(1004, other.to_string())),
        }
    }

    pub(super) fn sheet_argument(
        arg: &AutoValue,
        what: &str,
    ) -> Result<Option<SheetId>, AutoError> {
        match arg {
            AutoValue::Missing | AutoValue::Empty => Ok(None),
            AutoValue::Object(ObjectRef {
                key: ObjectKey::Worksheet { sheet, .. },
                ..
            }) => Ok(Some(*sheet)),
            _ => Err(AutoError::not_modelled(what, OWNER)),
        }
    }

    /// A Before or After argument: a worksheet of this workbook or the chart of one of its chart sheets. One of another
    /// workbook is a typed refusal: its sheet identity means nothing here (Excel copies or moves into that workbook).
    pub(super) fn local_sheet_argument(
        &self,
        arg: &AutoValue,
        what: &str,
    ) -> Result<Option<SheetId>, AutoError> {
        let AutoValue::Object(ObjectRef { key, .. }) = arg else { return Self::sheet_argument(arg, what) };
        let (workbook, sheet) = match key {
            ObjectKey::Worksheet { workbook, sheet } => (*workbook, *sheet),
            ObjectKey::Report { workbook, sheet, item: ReportItem::Chart(_) | ReportItem::ChartSheet, .. } => (*workbook, *sheet),
            _ => return Self::sheet_argument(arg, what),
        };
        if workbook != self.workbook_identity()? {
            return Err(AutoError::not_modelled(
                "Worksheet.Copy or Move Before/After a worksheet of another workbook",
                "dc-fa8cx",
            ));
        }
        if !matches!(key, ObjectKey::Worksheet { .. }) && !self.metadata()?.chart_sheets.contains(&sheet) {
            return Self::sheet_argument(arg, what);
        }
        Ok(Some(sheet))
    }

    /// A new chart sheet is named `Chart<n>`, n the lowest not in use (an assumption until the Windows run).
    pub(super) fn new_chart_sheet_name(model: &ModelRoot) -> String {
        new_chart_sheet_name(model)
    }

    /// Excel names a new sheet `Sheet<n>`, n starting one above the sheet count and rising past names in use.
    fn new_sheet_name(model: &ModelRoot) -> String {
        (model.sheets().len() as u32 + 1..)
            .map(|n| format!("Sheet{n}"))
            .find(|name| {
                !model.sheets().iter().any(|s| {
                    calc_value::workbook_names_equal(&s.name().text().to_string_lossy(), name)
                })
            })
            .expect("a free sheet name")
    }

    fn sheets_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if matches!(target.key, ObjectKey::DialogSheets(_) | ObjectKey::MacroSheets(_)) {
            return Err(AutoError::not_modelled(
                "DialogSheets.Add",
                "dc-oxh8w.57",
            ));
        }
        if call.args.len() > 4 {
            return Err(geometry::bad_count());
        }
        let mut result = Ok(AutoValue::Empty);
        let reply = self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let before = self.local_sheet_argument(
                call.arg(0),
                "Sheets.Add Before as other than a worksheet",
            )?;
            let after = self.local_sheet_argument(
                call.arg(1),
                "Sheets.Add After as other than a worksheet",
            )?;
            if before.is_some() && after.is_some() {
                return Err(AutoError::excel(
                    1004,
                    "Application-defined or object-defined error",
                ));
            }
            let count = match call.arg(2) {
                AutoValue::Missing | AutoValue::Empty => 1,
                other => geometry::integer(other)?,
            };
            if !(1..=255).contains(&count) {
                return Err(AutoError::excel(
                    1004,
                    "Application-defined or object-defined error",
                ));
            }
            // Charts.Add makes chart sheets whatever its (absent) Type; Sheets.Add takes xlWorksheet or xlChart.
            let chart = match (&target.key, call.arg(3)) {
                (ObjectKey::Charts(_), _) => true,
                (_, AutoValue::Missing | AutoValue::Empty) => false,
                (_, other) => match geometry::integer(other)? {
                    XL_WORKSHEET => false,
                    XL_CHART => true,
                    _ => {
                        return Err(AutoError::not_modelled(
                            "Sheets.Add of a sheet type other than xlWorksheet or xlChart",
                            OWNER,
                        ));
                    }
                },
            };
            let model = session.host().model();
            let order: Vec<SheetId> = model.sheets().iter().map(|s| s.id()).collect();
            let position_of = |sheet: SheetId| {
                order.iter().position(|s| *s == sheet).ok_or_else(|| {
                    AutoError::excel(1004, "Application-defined or object-defined error")
                })
            };
            // Before the active sheet unless told otherwise. A new chart sheet never stands behind the last sheet: it goes before
            // that one (Excel 16.0.20729).
            let position = match (before, after) {
                (None, Some(sheet)) if chart && order.last() == Some(&sheet) => order.len(),
                (Some(sheet), _) => position_of(sheet)? + 1,
                (_, Some(sheet)) => position_of(sheet)? + 2,
                _ => {
                    position_of(self.book_active(&meta).map(|at| at.sheet()).ok_or_else(|| {
                        AutoError::not_modelled("Sheets.Add without an active sheet", OWNER)
                    })?)?
                        + 1
                }
            };
            // Count sheets go in as one block before or after the anchor; the first becomes the active sheet.
            let mut progress = None;
            let mut first_added = None;
            // Excel numbers a new chart's series from its automatic source: the selection of the sheet it is added from.
            let from_sheet = self.book_active(&meta).map(|at| at.sheet());
            let unique_start = from_sheet
                .and_then(|sheet| Self::selection_data(session, sheet))
                .map_or(0, |area| Self::automatic_series(session, area));
            for step in 0..count as usize {
                let known: Vec<SheetId> = session
                    .host()
                    .model()
                    .sheets()
                    .iter()
                    .map(|s| s.id())
                    .collect();
                let change = if chart {
                    SheetChange::AddChart {
                        name: Self::new_chart_sheet_name(session.host().model()),
                    }
                } else {
                    SheetChange::Add {
                        name: Self::new_sheet_name(session.host().model()),
                    }
                };
                progress = Self::sheet_command(session, None, change)?.or(progress);
                let added = session
                    .host()
                    .model()
                    .sheets()
                    .iter()
                    .map(|s| s.id())
                    .find(|id| !known.contains(id))
                    .expect("the added sheet");
                let at = position + step;
                if at != known.len() + 1 {
                    progress = Self::sheet_command(
                        session,
                        Some(added),
                        SheetChange::Move {
                            position: at as u32,
                        },
                    )?
                    .or(progress);
                }
                if chart {
                    let receipt = session.execute(SessionCommand::Command(WorkbookCommand::ChartCreateEmpty {
                            sheet: added,
                            revision: session.host().revision().get(),
                            kind: "column".into(),
                            place: [0.0; 4].map(crate::Points::new),
                            title: None,
                            legend: true,
                            unique_start,
                        }),
                    );
                    if let Some(error) = receipt.error {
                        return Err(AutoError::excel(1004, error.to_string()));
                    }
                }
                session.notify_document_event(crate::DocumentEvent::NewSheet { sheet: added });
                // Each new sheet becomes the active one, before the next is made.
                let first = CellKey::new(added, 1, 1).map_err(|_| geometry::type_mismatch())?;
                self.select_announced(session, crate::Selection::cell(first));
                first_added.get_or_insert(added);
            }
            let added = first_added.expect("at least one sheet");
            Self::settle(session, progress, call)?;
            self.context_changed(session);
            result = if chart {
                Self::chart_of_sheet(&*self.metadata()?, added)
            } else {
                Ok(AutoValue::Object(object(
                    "Worksheet",
                    ObjectKey::Worksheet {
                        workbook: self.metadata()?.workbook,
                        sheet: added,
                    },
                )))
            };
            Ok(AutoValue::Empty)
        });
        reply?;
        result
    }

    pub(super) fn worksheet_sheet(target: &ObjectRef) -> Result<SheetId, AutoError> {
        match target.key {
            ObjectKey::Worksheet { sheet, .. } => Ok(sheet),
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn sheet_change(&self, target: &ObjectRef, call: &Call<'_>, change: SheetChange) -> Reply {
        let sheet = Self::worksheet_sheet(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            // Macros hear that the active sheet is left while it is still there (Excel 16.0.20729, EventQuestions).
            if matches!(change, SheetChange::Remove)
                && Self::session_active_sheet(session) == Some(sheet)
                && !session.host().structure_protected()
                && let Some(next) = session.adjacent_visible_sheet(sheet).map(|tab| tab.id())
            {
                self.put_in_front(session, meta.workbook, next)?;
            }
            let progress = Self::sheet_command(session, Some(sheet), change.clone())?;
            Self::settle(session, progress, call)?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// Puts another sheet in front, with the events of it.
    fn put_in_front(&self, session: &mut HostSession, workbook: u64, sheet: SheetId) -> Result<(), AutoError> {
        // `session` holds the first window's view, whichever window is active.
        let activate = ViewCommand::Activate { workbook, window: 1, sheet };
        HostRuntime::apply_view(self.actor(), session, &activate)
            .map_err(|_| AutoError::excel(1004, "Activate method of Worksheet class failed"))?;
        self.runtime().announce_selection(self.actor(), workbook);
        Ok(())
    }

    fn worksheet_set_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [name] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let name = name.as_text().ok_or_else(geometry::type_mismatch)?;
        self.sheet_change(target, call, SheetChange::Rename { name })
    }

    fn visibility_sheet(target: &ObjectRef, meta: &BookView) -> Result<SheetId, AutoError> {
        match target.key {
            ObjectKey::Report { sheet, item: ReportItem::Chart(_) | ReportItem::ChartSheet, .. } => {
                if meta.chart_sheets.contains(&sheet) {
                    Ok(sheet)
                } else {
                    Err(AutoError::not_modelled("Chart.Visible on an embedded chart", OWNER))
                }
            }
            _ => Self::worksheet_sheet(target),
        }
    }

    /// Sheet visibility: xlSheetVisible -1, xlSheetHidden 0, xlSheetVeryHidden 2.
    fn sheet_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.with_target(target, |_, meta| {
            no_args(call)?;
            let sheet = Self::visibility_sheet(target, meta)?;
            let visibility = meta
                .model
                .sheet_by_id(sheet)
                .ok_or_else(geometry::type_mismatch)?
                .visibility();
            Ok(AutoValue::I4(match visibility {
                SheetVisibility::Visible => -1,
                SheetVisibility::Hidden => 0,
                SheetVisibility::VeryHidden => 2,
            }))
        })
    }

    /// Set a tab's visibility with the same workbook command used by worksheet tabs.
    fn sheet_set_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let failed = || {
            if matches!(target.key, ObjectKey::Worksheet { .. }) {
                AutoError::excel(
                    1004,
                    "Unable to set the Visible property of the Worksheet class",
                )
            } else {
                AutoError::not_modelled("Chart.Visible on an invalid visibility change", OWNER)
            }
        };
        let visibility = match value {
            AutoValue::Bool(true) => SheetVisibility::Visible,
            AutoValue::Bool(false) => SheetVisibility::Hidden,
            AutoValue::I2(_) | AutoValue::I4(_) | AutoValue::R4(_) | AutoValue::R8(_) => {
                match crate::automation::report_draw::number(value)? {
                    n if n == -1.0 => SheetVisibility::Visible,
                    n if n == 0.0 => SheetVisibility::Hidden,
                    n if n == 2.0 => SheetVisibility::VeryHidden,
                    _ => return Err(failed()),
                }
            }
            _ => return Err(geometry::type_mismatch()),
        };
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let sheet = Self::visibility_sheet(target, &meta)?;
            let replacement = if visibility != SheetVisibility::Visible {
                session.adjacent_visible_sheet(sheet).map(|tab| tab.id())
            } else {
                None
            };
            if visibility != SheetVisibility::Visible && replacement.is_none() {
                return Err(failed());
            }
            let was_active = Self::session_active_sheet(session) == Some(sheet);
            let progress =
                Self::sheet_command(session, Some(sheet), SheetChange::SetVisibility(visibility))?;
            Self::settle(session, progress, call)?;
            if was_active && let Some(next_sheet) = replacement {
                self.put_in_front(session, meta.workbook, next_sheet)?;
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    fn worksheet_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if let Some(confirmed) = self.confirm_delete(Self::worksheet_sheet(target)?)
            && !confirmed?
        {
            return Ok(AutoValue::Bool(false));
        }
        self.sheet_change(target, call, SheetChange::Remove)
    }

    /// Excel asks before it deletes a worksheet that holds a value, unless `DisplayAlerts` is off (dc-2qcff).
    /// `None` where it would ask and no page runs the macro.
    fn confirm_delete(&self, sheet: SheetId) -> Option<Result<bool, AutoError>> {
        if !self.runtime().display_alerts() {
            return Some(Ok(true));
        }
        let asks = self.with_access(|access| Ok(match access {
            Access::Session(session, _) => {
                let host = session.host();
                // What is refused anyway is not asked about.
                let others = host.sheets().iter().any(|tab| tab.id() != sheet && Self::visible_sheet(session, tab.id()));
                let refused = !others || host.structure_protected();
                !refused && host.used_area(sheet).is_some()
            }
            Access::Invocation(_) => false,
        }));
        match asks {
            Ok(true) => {
                let text = "This sheet will be permanently deleted. Do you want to continue?";
                self.host.confirm(text, "Delete", "delete-sheet")
            }
            other => Some(other.map(|_| true)),
        }
    }

    /// `Sheets.Delete`: the sheets of the collection, all or none.
    fn sheets_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let several: Option<Vec<SheetId>> = match &target.key {
            ObjectKey::SheetGroup { sheets, .. } => (sheets.len() > 1).then(|| sheets.clone()),
            _ => {
                let mut all = Vec::new();
                self.with_target(target, |_, meta| {
                    all = self.listed(target, meta).iter().map(|tab| tab.id()).collect();
                    Ok(AutoValue::Empty)
                })?;
                Some(all)
            }
        };
        if let Some(sheets) = several
            && !self.runtime().display_alerts()
        {
            // Excel deletes none when it cannot delete all: one visible sheet has to stay.
            let left = self.with_target(target, |access, meta| {
                let session = Self::session_of(access, call)?;
                let stays = |tab: &&calc_doc_model::SheetEntry| !sheets.contains(&tab.id()) && Self::visible_sheet(session, tab.id());
                Ok(AutoValue::I4(meta.model.sheets().iter().filter(stays).count() as i32))
            })?;
            if matches!(left, AutoValue::I4(0)) {
                return Err(AutoError::excel(1004, NO_VISIBLE_SHEET));
            }
            for tab in self.tabs(target)? {
                self.invoke_named(&tab, "Delete", InvokeKind::Method, &[])?;
            }
            return Ok(AutoValue::Bool(true));
        }
        let ObjectKey::SheetGroup { sheets, selection_snapshot: true, .. } = &target.key else {
            return Err(AutoError::not_modelled("Sheets.Delete of a general sheet collection", OWNER));
        };
        let [sheet] = sheets.as_slice() else {
            return Err(AutoError::not_modelled("Sheets.Delete of a group", OWNER));
        };
        let tab = self.with_target(target, |_, meta| {
            if meta.chart_sheets.contains(sheet) || meta.dialog_sheets.contains(sheet) {
                return Err(AutoError::not_modelled("Sheets.Delete of a chart or dialog sheet", OWNER));
            }
            Self::project_sheet(meta, *sheet)
        })?;
        let AutoValue::Object(tab) = tab else { return Err(geometry::type_mismatch()) };
        match self.confirm_delete(*sheet) {
            Some(Ok(true)) => self.sheet_change(&tab, call, SheetChange::Remove),
            Some(Ok(false)) => Ok(AutoValue::Bool(false)),
            Some(Err(error)) => Err(error),
            None => Err(AutoError::not_modelled("Sheets.Delete with a confirmation dialog", OWNER)),
        }
    }

    fn worksheet_move(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let sheet = Self::worksheet_sheet(target)?;
        if let Some(book) = self.may_leave(call, 1)? {
            let names = self.sheets_to_another_book(target, |_| vec![sheet], true, call)?.unwrap_or_default();
            return self.sheets_leave(&[sheet], &names, &book, call);
        }
        let (before, after) = self.move_anchors(call)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            if before.is_none() && after.is_none() {
                return self.copy_to_new_book(session, &[sheet], true, call);
            }
            Self::move_one(session, sheet, before, after, call)?;
            // Excel ww22: the moved sheet becomes the active one (a hidden one cannot be).
            if Self::visible_sheet(session, sheet) {
                self.activate_in_session(session, sheet, "Worksheet", "Move")?;
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// Sheets.Move / Worksheets.Move: every sheet the collection lists moves, in order, to the Before or
    /// After anchor, or into a new workbook when neither is given.
    fn sheets_move(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if matches!(target.key, ObjectKey::DialogSheets(_) | ObjectKey::MacroSheets(_)) {
            return Err(AutoError::not_modelled(
                "DialogSheets.Move",
                "dc-oxh8w.57",
            ));
        }
        let mut sheets = Vec::new();
        self.with_target(target, |_, meta| {
            sheets = self.listed(target, meta).iter().map(|s| s.id()).collect();
            Ok(AutoValue::Empty)
        })?;
        if let Some(book) = self.may_leave(call, sheets.len())? {
            let names = self.sheets_to_another_book(target, |_| sheets.clone(), true, call)?.unwrap_or_default();
            return self.sheets_leave(&sheets, &names, &book, call);
        }
        let (before, after) = self.move_anchors(call)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let listed: Vec<SheetId> = self.listed(target, &meta).iter().map(|s| s.id()).collect();
            if before.is_none() && after.is_none() {
                return self.copy_to_new_book(session, &listed, true, call);
            }
            // ww22 (Excel 16.0.20625): an anchor inside the moved group changes nothing.
            let inside = before
                .or(after)
                .is_some_and(|anchor| listed.contains(&anchor));
            let first = listed.first().copied();
            let mut after = after;
            if !inside {
                for sheet in listed {
                    Self::move_one(session, sheet, before, after, call)?;
                    if after.is_some() {
                        after = Some(sheet);
                    }
                }
            }
            // The first moved sheet (tab order) becomes the active sheet.
            if let Some(first) = first {
                self.activate_moved(session, first)?;
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    /// Makes `sheet` the active sheet with the selection it last held, else the one it was saved with.
    fn activate_moved(&self, session: &mut HostSession, sheet: SheetId) -> Result<(), AutoError> {
        if Self::session_active_sheet(session) == Some(sheet) {
            return Ok(());
        }
        let selection = session.selection_on(sheet);
        let receipt =
            self.select_announced(session, selection);
        match receipt.error {
            None => Ok(()),
            Some(other) => Err(AutoError::excel(1004, other.to_string())),
        }
    }

    fn move_anchors(
        &self,
        call: &Call<'_>,
    ) -> Result<(Option<SheetId>, Option<SheetId>), AutoError> {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let before = self.local_sheet_argument(
            call.arg(0),
            "Worksheet.Move Before as other than a worksheet",
        )?;
        let after = self.local_sheet_argument(
            call.arg(1),
            "Worksheet.Move After as other than a worksheet",
        )?;
        if before.is_some() && after.is_some() {
            return Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ));
        }
        Ok((before, after))
    }

    fn move_one(
        session: &mut HostSession,
        sheet: SheetId,
        before: Option<SheetId>,
        after: Option<SheetId>,
        call: &Call<'_>,
    ) -> Result<(), AutoError> {
        let order: Vec<SheetId> = session
            .host()
            .model()
            .sheets()
            .iter()
            .map(|s| s.id())
            .collect();
        let index = |id: SheetId| order.iter().position(|s| *s == id);
        let from = index(sheet).ok_or_else(geometry::type_mismatch)?;
        let anchor = index(before.or(after).unwrap()).ok_or_else(geometry::type_mismatch)?;
        // Positions are those after the move: moving later removes the sheet from before the anchor.
        let slot = if after.is_some() { anchor + 1 } else { anchor };
        let position = if from < slot { slot } else { slot + 1 };
        let progress = Self::sheet_command(
            session,
            Some(sheet),
            SheetChange::Move {
                position: position as u32,
            },
        )?;
        Self::settle(session, progress, call)
    }
}

impl WorkbookAutomation {
    /// Define or redefine a name using one invariant A1 or R1C1 formula argument.
    fn names_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 11 {
            return Err(geometry::bad_count());
        }
        // The metadata options and localized formula arguments have their own semantics.
        for (index, what) in [
            (3, "MacroType"),
            (4, "ShortcutKey"),
            (5, "Category"),
            (8, "CategoryLocal"),
            (10, "RefersToR1C1Local"),
        ] {
            // xlNone for the kind of macro is what a name without one has.
            let nothing = matches!((index, call.arg(index)), (3, AutoValue::I4(-4142 | 3)));
            if !call.arg(index).is_missing() && !nothing {
                return Err(AutoError::not_modelled(format!("Names.Add {what}"), OWNER));
            }
        }
        let visible = match call.arg(2) {
            AutoValue::Missing => true,
            stated => super::drawing_facts::truth(stated)?,
        };
        let name = if call.arg(0).is_missing() { call.arg(6) } else { call.arg(0) }
            .as_text()
            .ok_or_else(|| AutoError::not_modelled("Names.Add without a Name text", OWNER))?;
        let r1c1 = !call.arg(9).is_missing();
        if r1c1 && !call.arg(1).is_missing() {
            return Err(AutoError::not_modelled("Names.Add with multiple formula arguments", OWNER));
        }
        let formula_argument = if r1c1 {
            (9, "RefersToR1C1")
        } else if call.arg(1).is_missing() && !call.arg(7).is_missing() {
            (7, "RefersToLocal")
        } else {
            (1, "RefersTo")
        };
        let formula = self.formula_argument(call.arg(formula_argument.0)).ok_or_else(|| {
            AutoError::not_modelled(format!("Names.Add {} of this kind", formula_argument.1), OWNER)
        })??;
        let formula = if formula_argument.0 == 7 { self.formula_of_region(&formula)? } else { formula };
        // RefersTo names the active sheet where the formula names none; what RefersToR1C1 gets stays as it is.
        let own = !r1c1;
        // RefersTo takes `=RC[-1]` too (Excel 16.0.20729).
        let r1c1 = r1c1 || crate::entry::reads_in_r1c1_only(&formula);
        let made = self.define_name_in(target, call, &name, &formula, r1c1, own)?;
        if !visible && let AutoValue::Object(own) = &made {
            self.invoke_named(own, "Visible", InvokeKind::Put, &[AutoValue::Bool(false)])?;
        }
        Ok(made)
    }

    /// What Names.Add and Name.RefersTo take: formula text; a text without `=` or a number, which the name then
    /// stands for; or a range, for its address.
    pub(super) fn formula_argument(&self, value: &AutoValue) -> Option<Result<String, AutoError>> {
        match value {
            AutoValue::Object(range @ ObjectRef { key: ObjectKey::Range(_) | ObjectKey::RangeView { .. }, .. }) => {
                Some(self.with_range(range, |_, meta, range, _| {
                    let sheet = sheet_name(meta, range.sheet())?;
                    Ok(AutoValue::text(&format!("={}", super::application::qualified_address(&sheet, range.areas()))))
                }).map(|text| text.as_text().unwrap_or_default()))
            }
            AutoValue::I2(_) | AutoValue::I4(_) | AutoValue::R8(_) => {
                super::report_draw::number(value).ok().map(|number| Ok(format!("={number}")))
            }
            value => value.as_text().map(|text| {
                Ok(if text.starts_with('=') { text } else { format!("=\"{}\"", text.replace('"', "\"\"")) })
            }),
        }
    }

    /// Define or redefine `name` in A1 formula text, as the Names collection `target` does.
    pub(super) fn define_name(&self, target: &ObjectRef, call: &Call<'_>, name: &str, formula: &str) -> Reply {
        self.define_name_in(target, call, name, formula, false, false)
    }

    fn define_name_in(&self, target: &ObjectRef, call: &Call<'_>, name: &str, formula: &str, r1c1: bool, own: bool) -> Reply {
        // "Sheet1!Local" (or 'My Sheet'!Local) is a worksheet-scoped name; the sheet must exist.
        let (sheet_part, name) = match name.rfind('!') {
            Some(at) => (Some(name[..at].to_owned()), name[at + 1..].to_owned()),
            None => (None, name.to_owned()),
        };
        let mut result = Ok(AutoValue::Empty);
        let reply = self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let scope = match &sheet_part {
                None => match target.key {
                    // Worksheet.Names.Add scopes a bare name to that worksheet.
                    ObjectKey::SheetNames { sheet, .. } => calc_doc_model::NameScope::Sheet(sheet),
                    _ => calc_doc_model::NameScope::Workbook,
                },
                Some(part) => {
                    let wanted = match part.strip_prefix('\'').and_then(|p| p.strip_suffix('\'')) {
                        Some(quoted) => quoted.replace("''", "'"),
                        None => part.clone(),
                    };
                    let sheet = session
                        .host()
                        .model()
                        .sheets()
                        .iter()
                        .find(|s| {
                            calc_value::workbook_names_equal(
                                &s.name().text().to_string_lossy(),
                                &wanted,
                            )
                        })
                        .map(|s| s.id())
                        .ok_or_else(|| {
                            AutoError::excel(1004, "Application-defined or object-defined error")
                        })?;
                    if let ObjectKey::SheetNames {
                        sheet: owner_sheet, ..
                    } = target.key
                        && owner_sheet != sheet
                    {
                        return Err(AutoError::not_modelled(
                            "Worksheet.Names.Add with another worksheet's qualifier",
                            OWNER,
                        ));
                    }
                    calc_doc_model::NameScope::Sheet(sheet)
                }
            };
            let formula = if r1c1 {
                let model = session.host().model();
                let sheet = match scope {
                    calc_doc_model::NameScope::Sheet(sheet) => Some(sheet),
                    calc_doc_model::NameScope::Workbook => Self::session_active_sheet(session),
                }
                .ok_or_else(|| AutoError::not_modelled("Names.Add RefersToR1C1 without a worksheet", OWNER))?;
                let body = formula.strip_prefix('=').expect("Names.Add requires a formula");
                calc_engine::convert_defined_name_r1c1(model, body, sheet)
                    .ok_or_else(|| AutoError::not_modelled("Names.Add RefersToR1C1 formula syntax or reference", OWNER))?
            } else {
                formula.to_owned()
            };
            // `=$A$1` names the cell of the active sheet (Excel 16.0.20729: `RefersTo:="=RC[-1]"` reads back `=Sheet1!XFD1`).
            let formula = match Self::session_active_sheet(session).filter(|_| own) {
                Some(sheet) => own_sheet(session.host().model(), &formula, sheet),
                None => formula,
            };
            let existing = session
                .host()
                .model()
                .definitions()
                .name_table()
                .lookup(scope, &name)
                .map(|node| {
                    (
                        node.id(),
                        node.binding_version(),
                        node.definition().name.clone(),
                    )
                });
            if existing
                .as_ref()
                .is_some_and(|(_, _, spelling)| *spelling != name)
            {
                return Err(AutoError::not_modelled(
                    "Names.Add over an existing name spelled in another case",
                    OWNER,
                ));
            }
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::Name(NameEdit {
                    id: existing.as_ref().map(|(id, _, _)| *id),
                    version: existing.as_ref().map(|(_, version, _)| *version),
                    scope,
                    name: name.clone(),
                    formula: Some(formula),
                })),
            );
            if let Some(error) = receipt.error {
                return Err(AutoError::excel(1004, error.to_string()));
            }
            Self::settle(session, receipt.recalc, call)?;
            self.context_changed(session);
            let id = session
                .host()
                .model()
                .definitions()
                .name_table()
                .lookup(scope, &name)
                .map(|node| node.id())
                .ok_or_else(|| AutoError::not_modelled("Names.Add result lookup", OWNER))?;
            result = Ok(AutoValue::Object(object(
                "Name",
                ObjectKey::Name {
                    workbook: self.metadata()?.workbook,
                    id,
                },
            )));
            Ok(AutoValue::Empty)
        });
        reply?;
        result
    }
}

/// The name of a new chart sheet: `Chart` and the first free number.
pub(crate) fn new_chart_sheet_name(model: &ModelRoot) -> String {
    // The number counts the chart sheets there are, whatever their names (Excel 16.0.20729).
    let charts = model.sheets().iter().filter(|sheet| sheet.kind() == calc_doc_model::SheetKind::Chart).count() as u32;
    (charts + 1..)
        .map(|n| format!("Chart{n}"))
        .find(|name| {
            !model.sheets().iter().any(|s| {
                calc_value::workbook_names_equal(&s.name().text().to_string_lossy(), name)
            })
        })
        .expect("a free sheet name")
}

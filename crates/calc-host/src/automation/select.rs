//! Selection and activation members: Range.Select, Worksheet.Select, Worksheet.Activate and
//! Application.Goto (dc-oxh8w.46). Each moves the session's selection through `SkinIntent::Select`,
//! so selection events, interests and the active sheet follow the one route every user selection takes.
use super::*;
use crate::{IntentError, Selection};
use calc_doc_model::SheetVisibility;

/// The open bead that owns what this file refuses (grouped sheets, Goto without a Reference).
const OWNER: &str = "dc-oxh8w.49";

impl WorkbookAutomation {
    pub(super) fn register_select(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "Select", InvokeKind::Method, Self::range_select);
        handlers.on(
            "Range",
            "Activate",
            InvokeKind::Method,
            Self::range_activate,
        );
        handlers.on(
            "Worksheet",
            "Select",
            InvokeKind::Method,
            Self::worksheet_select,
        );
        handlers.on(
            "Worksheet",
            "Activate",
            InvokeKind::Method,
            Self::worksheet_activate,
        );
        handlers.on("DialogSheet", "Activate", InvokeKind::Method, |model, target, call| {
            no_args(call)?;
            model.activate_sheet(target, "DialogSheet")?;
            Ok(AutoValue::Empty)
        });
        handlers.on("Sheets", "Select", InvokeKind::Method, Self::sheets_select);
        handlers.on("Application", "Goto", InvokeKind::Method, Self::app_goto_remembering);
        handlers.on("Range", "Range", InvokeKind::Get, Self::range_range);
        handlers.on("Worksheet", "Rows", InvokeKind::Get, |m, t, c| {
            m.sheet_axis(t, c, RangeAxis::Rows)
        });
        handlers.on("Worksheet", "Columns", InvokeKind::Get, |m, t, c| {
            m.sheet_axis(t, c, RangeAxis::Columns)
        });
        handlers.on("Application", "Rows", InvokeKind::Get, |m, t, c| {
            m.sheet_axis(t, c, RangeAxis::Rows)
        });
        handlers.on("Application", "Columns", InvokeKind::Get, |m, t, c| {
            m.sheet_axis(t, c, RangeAxis::Columns)
        });
    }

    /// `Worksheet.Rows`/`Columns`, and `Application.Rows`/`Columns` on the active sheet: every row or column.
    fn sheet_axis(&self, target: &ObjectRef, call: &Call<'_>, axis: RangeAxis) -> Reply {
        if !matches!(target.key, ObjectKey::Worksheet { .. })
            && let Some(routed) = self.active_book_call(target, call)
        {
            return routed;
        }
        self.with_target(target, |access, meta| {
            no_args(call)?;
            let sheet = match &target.key {
                ObjectKey::Worksheet { sheet, .. } => *sheet,
                _ => match access {
                    Access::Invocation(context) => context
                        .user_view()
                        .map(|v| v.active_sheet)
                        .or_else(|| self.book_active(&meta).map(|at| at.sheet())),
                    _ => self.book_active(&meta).map(|at| at.sheet()),
                }
                .ok_or_else(|| {
                    AutoError::not_modelled("_Application.Rows without an active worksheet", OWNER)
                })?,
            };
            sheet_name(meta, sheet)?;
            self.acquire(
                access,
                &ReferenceLike::area(GridArea::full_sheet(sheet)),
                axis,
            )
        })
    }

    fn failed(class: &str, member: &str) -> AutoError {
        AutoError::excel(1004, format!("{member} method of {class} class failed"))
    }

    /// The sheet the user is on: the selection's sheet, else the document's active sheet, else the first.
    pub fn session_active_sheet(session: &HostSession) -> Option<SheetId> {
        session
            .selected_sheet()
            .or_else(|| {
                // The sheet the file was saved on may have been deleted since.
                let saved = session.host().loaded().active_sheet()?;
                session.host().model().sheet_by_id(saved).map(|tab| tab.id())
            })
            .or_else(|| session.host().sheets().first().map(|s| s.id()))
    }

    /// Select on `session` and tell the runtime's feed, as every selection this object model makes does.
    pub(super) fn select_announced(&self, session: &mut HostSession, selection: Selection) -> crate::IntentReceipt {
        self.runtime().app.selected_drawing.borrow_mut().take();
        let receipt = HostRuntime::select_on(session, selection);
        if receipt.error.is_none()
            && let Ok(workbook) = self.workbook_identity()
        {
            self.runtime().announce_selection(self.actor(), workbook);
        }
        receipt
    }

    fn select_intent(
        &self,
        session: &mut HostSession,
        selection: Selection,
        class: &str,
        member: &str,
    ) -> Result<(), AutoError> {
        match self.select_announced(session, selection).error {
            None => Ok(()),
            Some(IntentError::UnknownSheet(_)) => Err(Self::failed(class, member)),
            Some(other) => Err(AutoError::excel(1004, other.to_string())),
        }
    }

    pub(crate) fn visible_sheet(session: &HostSession, sheet: SheetId) -> bool {
        session
            .host()
            .model()
            .sheets()
            .iter()
            .find(|s| s.id() == sheet)
            .is_some_and(|s| s.visibility() == SheetVisibility::Visible)
    }

    /// The selection that selecting `held` makes: all its areas, the active cell the first area's first cell.
    fn range_selection(areas: &[GridArea]) -> Selection {
        Selection {
            active: areas.first().map(|a| a.first()),
            areas: areas.to_vec(),
        }
    }

    /// Select a worksheet range in this workbook for the late-bound DNA Calc view verb.
    pub fn select_view_range(&self, address: &str) -> Reply {
        self.with_write(|session| {
            let meta = self.metadata()?;
            let address = AutoValue::text(address);
            let range =
                self.range_argument(&mut Access::Session(session, false), &meta, &address, None)?;
            let areas = range.areas();
            let sheet = areas.first().ok_or_else(geometry::type_mismatch)?.sheet();
            if !Self::visible_sheet(session, sheet) {
                return Err(Self::failed("DnaCalc.View", "Select"));
            }
            self.select_intent(
                session,
                Self::range_selection(areas),
                "DnaCalc.View",
                "Select",
            )?;
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }

    fn held_of(target: &ObjectRef) -> Result<StoredReference, AutoError> {
        match &target.key {
            ObjectKey::Range(held)
            | ObjectKey::RangeView {
                reference: held, ..
            } => Ok(held.clone()),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// Select `areas` of one worksheet, which must be the active one, as `Range.Select` does.
    pub(super) fn select_areas(&self, areas: &[GridArea], class: &str, member: &str) -> Reply {
        self.with_write(|session| {
            if Self::session_active_sheet(session) != areas.first().map(|area| area.sheet()) {
                return Err(Self::failed(class, member));
            }
            let selection = session.expand_selection_for_merges(Self::range_selection(areas));
            self.select_intent(session, selection, class, member)?;
            self.context_changed(session);
            Ok(AutoValue::Bool(true))
        })
    }

    /// Range.Select: the range's sheet must be the active one, as in Excel (1004 otherwise).
    fn range_select(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let held = Self::held_of(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let range = self.resolve(&mut Access::Session(session, false), &held)?;
            let areas = range.areas();
            let sheet = areas
                .first()
                .map(|a| a.sheet())
                .ok_or_else(geometry::type_mismatch)?;
            if Self::session_active_sheet(session) != Some(sheet) {
                return Err(Self::failed("Range", "Select"));
            }
            let selection = session.expand_selection_for_merges(Self::range_selection(areas));
            self.select_intent(session, selection, "Range", "Select")?;
            self.context_changed(session);
            Ok(AutoValue::Bool(true))
        })
    }

    /// Range.Activate: the range's first cell becomes the active cell. Inside the current selection the selection
    /// stays (ww22: B2:D5 with A1:B2 selected makes B2 active, selection kept); a single cell outside it replaces the
    /// selection (ww20: F9); a multi-cell range whose first cell is outside is selected whole (ww24: D4:E5 over A1:B2).
    fn range_activate(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let held = Self::held_of(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let range = self.resolve(&mut Access::Session(session, false), &held)?;
            let [area] = range.areas() else {
                return Err(AutoError::not_modelled(
                    "Range.Activate on a multi-area range",
                    OWNER,
                ));
            };
            let mut selection = session.expand_selection_for_merges(Self::range_selection(&[*area]));
            let cell = selection
                .active
                .expect("a range with one area has an active cell");
            if Self::session_active_sheet(session) != Some(cell.sheet()) {
                return Err(Self::failed("Range", "Activate"));
            }
            let current = session.selection();
            if current.areas.iter().any(|area| area.contains(cell)) {
                selection.areas.clone_from(&current.areas);
            }
            self.select_intent(session, selection, "Range", "Activate")?;
            self.context_changed(session);
            Ok(AutoValue::Bool(true))
        })
    }

    /// Makes `sheet` the active sheet with the selection it last held (A1 when it never held one). A hidden sheet stays
    /// where it is, without an error (Excel 16.0, ww36 ds57).
    fn activate_sheet(&self, target: &ObjectRef, class: &str) -> Result<(), AutoError> {
        let sheet = Self::worksheet_sheet(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            if Self::visible_sheet(session, sheet) {
                self.activate_in_session(session, sheet, class, "Activate")?;
            }
            Ok(AutoValue::Empty)
        })?;
        self.come_to_front().map(|_| ())
    }

    /// Makes the visible `sheet` active with the selection it last held (A1 when it never held one).
    pub(super) fn activate_in_session(
        &self,
        session: &mut HostSession,
        sheet: SheetId,
        class: &str,
        member: &str,
    ) -> Result<(), AutoError> {
        let before = session.selection().clone();
        let workbook = self.workbook_identity()?;
        let number = self.runtime().active_window(workbook);
        if number != 1 {
            let id = crate::runtime::window_table::WindowId { workbook, number };
            return self.runtime().activate_other_window(self.actor(), id, sheet, session);
        }
        HostRuntime::apply_view(self.actor(), session, &ViewCommand::Activate { workbook, window: 1, sheet })
            .map_err(|_| Self::failed(class, member))?;
        if session.selection() != before {
            self.runtime().announce_selection(self.actor(), workbook);
        }
        self.context_changed(session);
        Ok(())
    }

    /// Excel ww24/c case 6. Adding a worksheet leaves the active tab and range in place.
    /// Select replaces the group by default, even when the target is already active.
    fn worksheet_select(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        let replace = geometry::flag(call.arg(0), true)?;
        let sheet = Self::worksheet_sheet(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            if !Self::visible_sheet(session, sheet) {
                return Err(Self::failed("Worksheet", "Select"));
            }
            let runtime = self.runtime();
            let workbook = meta.workbook;
            let number = runtime.active_window(workbook);
            let id = crate::runtime::window_table::WindowId { workbook, number };
            let cell = runtime.windows.selection_cell(id);
            let changed = if replace {
                let already_active = cell.borrow().sheet().or_else(|| Self::session_active_sheet(session)) == Some(sheet);
                let previous = std::mem::take(&mut cell.borrow_mut().grouped);
                if let Err(error) = self.activate_in_session(session, sheet, "Worksheet", "Select") {
                    cell.borrow_mut().grouped = previous;
                    return Err(error);
                }
                // Activation already publishes a tab change.
                !previous.is_empty() && already_active
            } else {
                let active = cell.borrow().sheet().or_else(|| Self::session_active_sheet(session))
                    .ok_or_else(|| Self::failed("Worksheet", "Select"))?;
                if ![active, sheet].iter().all(|&id| meta.model.sheet_by_id(id)
                    .is_some_and(|tab| tab.kind() == calc_doc_model::SheetKind::Worksheet))
                {
                    return Err(AutoError::not_modelled("Grouping non-worksheet tabs", "dc-xf7g3"));
                }
                if active == sheet {
                    false
                } else {
                    let mut state = cell.borrow_mut();
                    state.grouped.insert(active);
                    state.grouped.insert(sheet)
                }
            };
            if changed {
                runtime.publish(self.actor(), RuntimeEvent::Selection { workbook, window: number });
            }
            Ok(AutoValue::Bool(true))
        })
    }

    /// The tabs of a collection as objects, in its order.
    pub(super) fn tabs(&self, target: &ObjectRef) -> Result<Vec<ObjectRef>, AutoError> {
        let AutoValue::I4(count) = self.invoke_named(target, "Count", InvokeKind::Get, &[])? else {
            return Err(geometry::type_mismatch());
        };
        (1..=count).map(|at| match self.invoke_named(target, "Item", InvokeKind::Get, &[AutoValue::I4(at)])? {
            AutoValue::Object(tab) => Ok(tab),
            _ => Err(geometry::type_mismatch()),
        }).collect()
    }

    /// `Sheets(Array("A", "B")).Select`: the first tab is active, and the others are grouped with it.
    fn sheets_select(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        for (at, tab) in self.tabs(target)?.iter().enumerate() {
            let replace = if at == 0 { call.arg(0).clone() } else { AutoValue::Bool(false) };
            self.invoke_named(tab, "Select", InvokeKind::Method, &[replace])?;
        }
        Ok(AutoValue::Bool(true))
    }

    fn worksheet_activate(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.activate_sheet(target, "Worksheet")?;
        Ok(AutoValue::Empty)
    }

    /// Makes this workbook the active one, as what activates one of its sheets does (Excel 16.0.20729).
    pub(super) fn come_to_front(&self) -> Reply {
        let own = self.metadata()?.workbook;
        if self.runtime().active_workbook() == Some(own) {
            return Ok(AutoValue::Empty);
        }
        self.switching(false, || {
            self.make_active(own);
            Ok(AutoValue::Empty)
        })
    }

    /// Application.Goto(Reference, Scroll): selects the range, activating its sheet; Scroll moves a window
    /// DNA Calc does not have, so it is read and ignored. Text is R1C1 (relative to the active cell), A1 or a
    /// defined name; an omitted Reference needs Excel's last-Goto memory (dc-oxh8w.49).
    pub(super) fn app_goto(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        geometry::flag(call.arg(1), false)?;
        // A range of another open workbook goes to that workbook; text and the remembered range to the active one.
        let routed = match call.arg(0) {
            AutoValue::Object(ObjectRef {
                key: ObjectKey::Range(reference) | ObjectKey::RangeView { reference, .. },
                ..
            }) => self.range_book_call(reference, target, call),
            _ => self.active_book_call(target, call),
        };
        if let Some(routed) = routed {
            return routed;
        }
        // Where the last Goto went is still selected: back to what was selected before it.
        if call.arg(0).is_missing() && self.runtime().app.last_goto.borrow().is_some() {
            let place = |range: AutoValue| {
                let AutoValue::Object(range) = range else { return None };
                self.invoke_named(&range, "Address", InvokeKind::Get, &[AutoValue::Missing, AutoValue::Missing, AutoValue::Missing, AutoValue::Bool(true)])
                    .ok().and_then(|text| text.as_text())
            };
            let last = self.runtime().app.last_goto.borrow().clone().map(|(_, held)| AutoValue::Object(super::object("Range", ObjectKey::Range(held))));
            let selected = self.invoke_named(target, "Selection", InvokeKind::Get, &[]).ok().and_then(place);
            if selected.is_some() && selected == last.and_then(place)
                && let Ok(previous @ AutoValue::Object(_)) = self.invoke_named(target, "PreviousSelections", InvokeKind::Get, &[AutoValue::I4(1)])
            {
                return self.invoke_named(target, "Goto", InvokeKind::Method, &[previous, call.arg(1).clone()]).map(|_| AutoValue::Empty);
            }
        }
        let held = match call.arg(0) {
            AutoValue::Object(object) => {
                let held = Self::held_of(object)?;
                if !self.owns_range(&held) {
                    return Err(AutoError::not_modelled(
                        "Application.Goto across workbooks",
                        OWNER,
                    ));
                }
                Some(held)
            }
            // Excel: the destination is the last range Goto selected. Before any Goto, Excel's answer is
            // not recorded here (dc-oxh8w.49, RUN-ON-WINDOWS item 4): typed refusal.
            AutoValue::Missing | AutoValue::Empty if self.runtime().app.last_goto.borrow().is_none() => {
                return Err(AutoError::not_modelled(
                    "Application.Goto without a Reference before any Goto",
                    OWNER,
                ));
            }
            AutoValue::Missing | AutoValue::Empty => None,
            AutoValue::Text(_) => None,
            _ => return Err(AutoError::excel(1004, "Reference isn't valid.")),
        };
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let remembered = if held.is_none() && call.arg(0).as_text().is_none() {
                self.runtime().app.last_goto.borrow().clone()
            } else {
                None
            };
            if let Some((holder, held_goto)) = remembered {
                if holder != meta.workbook {
                    return Err(AutoError::not_modelled("Application.Goto back to another workbook's range", OWNER));
                }
                let range = self.resolve(&mut Access::Session(session, false), &held_goto)?;
                let areas = range.areas();
                let sheet = areas
                    .first()
                    .map(|a| a.sheet())
                    .ok_or_else(geometry::type_mismatch)?;
                if !Self::visible_sheet(session, sheet) || session.host().going_refused(sheet, areas) {
                    return Err(goto_refused());
                }
                self.select_intent(session, Self::range_selection(areas), "Application", "Goto")?;
                self.context_changed(session);
                return Ok(AutoValue::Empty);
            }
            let range = match &held {
                Some(held) => self.resolve(&mut Access::Session(session, false), held)?,
                None => {
                    // R1C1 text, relative to the active cell; anything else is read as A1 or a defined name.
                    let text = call.arg(0).as_text().unwrap_or_default();
                    let active = Self::session_active_sheet(session)
                        .and_then(|sheet| {
                            session.selection().active.filter(|at| at.sheet() == sheet)
                        })
                        .or(self.book_active(&meta));
                    let spelled = crate::c_api_commands::r1c1_text_to_a1(&text, || {
                        active
                            .map(|at| (at.row(), at.column()))
                            .ok_or_else(|| crate::c_api_commands::XlcError::Operand("active cell"))
                    })
                    .unwrap_or(text);
                    let mut access = Access::Session(session, false);
                    self.range_argument(&mut access, &meta, &AutoValue::text(&spelled), None)?
                }
            };
            let areas = range.areas();
            let sheet = areas
                .first()
                .map(|a| a.sheet())
                .ok_or_else(geometry::type_mismatch)?;
            if !Self::visible_sheet(session, sheet) || session.host().going_refused(sheet, areas) {
                return Err(goto_refused());
            }
            self.select_intent(session, Self::range_selection(areas), "Application", "Goto")?;
            let stored = self.retain_range(&mut Access::Session(session, false), &range)?;
            let previous = self.runtime().app.last_goto.borrow_mut().replace((meta.workbook, stored));
            if let Some((holder, old)) = previous {
                self.release_stored_of(holder, &old);
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })?;
        self.come_to_front()
    }
}

/// A cell that protection keeps from being selected, or one of a hidden sheet (Excel 16.0.20729).
fn goto_refused() -> AutoError {
    AutoError::excel(1004, "Method 'Goto' of object '_Application' failed")
}

/// Whether `text` is a plain A1 cell or cell:cell reference (`B2`, `$B$2:C3`), which Range.Range reads relative
/// to the range's top-left cell; names, whole rows and columns and unions are not.
fn plain_a1_area(text: &str) -> bool {
    let cell = |part: &str| {
        let part = part.strip_prefix('$').unwrap_or(part);
        let letters = part.chars().take_while(|c| c.is_ascii_alphabetic()).count();
        let rest = part[letters..]
            .strip_prefix('$')
            .unwrap_or(&part[letters..]);
        (1..=3).contains(&letters) && !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
    };
    let mut parts = text.split(':');
    let (first, second) = (parts.next().unwrap_or(""), parts.next());
    cell(first) && second.is_none_or(cell) && parts.next().is_none()
}

impl WorkbookAutomation {
    /// Range.Range(Cell1, Cell2): a cell or area given as text is read relative to this range's top-left cell
    /// (`Range("B2:C3").Range("A1")` is B2); a Range object is used as it is; two arguments span both.
    fn range_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        self.with_range(target, |access, meta, range, _| {
            let origin = range
                .areas()
                .first()
                .ok_or_else(geometry::type_mismatch)?
                .first();
            let mut spans = Vec::new();
            for arg in call.args.iter().take(2) {
                if matches!(arg, AutoValue::Missing) {
                    continue;
                }
                if matches!(
                    arg,
                    AutoValue::Empty | AutoValue::Null | AutoValue::Error(_) | AutoValue::Bool(_)
                ) {
                    return Err(AutoError::excel(1004, ""));
                }
                let area = match arg {
                    AutoValue::Text(_)
                        if !plain_a1_area(
                            &arg.as_text().unwrap_or_default().trim().replace(' ', ""),
                        ) =>
                    {
                        return Err(AutoError::not_modelled(
                            "Range.Range with a name, whole row or column or union",
                            OWNER,
                        ));
                    }
                    _ => {
                        let found = self.range_argument(access, meta, arg, Some(origin.sheet()))?;
                        if found.area_count() != 1 {
                            return Err(AutoError::excel(1004, ""));
                        }
                        found.areas()[0]
                    }
                };
                let area = if matches!(arg, AutoValue::Text(_)) {
                    let (dr, dc) = (origin.row() - 1, origin.column() - 1);
                    let first = CellKey::new(
                        area.sheet(),
                        area.first().row() + dr,
                        area.first().column() + dc,
                    )
                    .map_err(|_| AutoError::excel(1004, ""))?;
                    let last = CellKey::new(
                        area.sheet(),
                        area.last().row() + dr,
                        area.last().column() + dc,
                    )
                    .map_err(|_| AutoError::excel(1004, ""))?;
                    GridArea::new(first, last).map_err(|_| AutoError::excel(1004, ""))?
                } else {
                    area
                };
                if area.sheet() != origin.sheet() {
                    return Err(AutoError::excel(1004, ""));
                }
                spans.push(area);
            }
            let first = spans.first().ok_or_else(geometry::bad_count)?;
            let (mut top, mut left, mut bottom, mut right) = (
                first.first().row(),
                first.first().column(),
                first.last().row(),
                first.last().column(),
            );
            for a in &spans {
                top = top.min(a.first().row());
                left = left.min(a.first().column());
                bottom = bottom.max(a.last().row());
                right = right.max(a.last().column());
            }
            let sheet = origin.sheet();
            let area = GridArea::new(
                CellKey::new(sheet, top, left).map_err(|_| AutoError::excel(1004, ""))?,
                CellKey::new(sheet, bottom, right).map_err(|_| AutoError::excel(1004, ""))?,
            )
            .map_err(|_| AutoError::excel(1004, ""))?;
            self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells)
        })
    }
}

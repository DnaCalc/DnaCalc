//! The runtime's command entry (HOST_LAYERS 5.5, dc-mjtfh): `HostRuntime::execute_view(actor, command)`
//! runs a view command against the session of the workbook it names. The ingress follows from the
//! actor, not from a field the caller picks (the bug of HOST_LAYERS 3.1): a person's gesture is
//! user-interface order, every other actor is automation order. Names are provisional.
//!
//! The runtime holds a shared handle to each workbook's session (`HostRuntime::adopt`);
//! the runtime's registry is the calculation domain: one set of sessions (dc-9cbv9).
use crate::automation::{HostRuntime, busy};
use calc_func::{Processor, ProcessorUnavailable};
use calc_object_model::AutoError;
use std::{cell::RefCell, rc::Rc};
use crate::{CommandIngress, IntentError, Selection, SkinIntent};

/// Who issues a command. The origin decides the ingress and, later, the audit entry and the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Actor {
    /// A person, through a view.
    User,
    /// A VBA macro.
    Macro,
    /// A COM client, the C API or an Office.js add-in.
    Face,
    /// A hosting caller (Rust, C, Python, .NET).
    Hosting,
    /// An agent or an extension.
    Agent,
}

impl Actor {
    /// A person's gesture is user-interface order; macro, COM, hosting and agent are automation order.
    pub fn ingress(self) -> CommandIngress {
        match self {
            Actor::User => CommandIngress::UserInterface,
            _ => CommandIngress::Automation,
        }
    }
}

/// A command on view state (HOST_LAYERS 5.5); more variants follow with the window table's selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewCommand {
    /// Select areas in window `window` (the workbook's first is 1), with the active cell. A window other than the
    /// first holds its own selection in the window table; a window that is not open is refused.
    Select { workbook: u64, window: u32, selection: Selection },
    /// Set the zoom of window `window` (the workbook's first is 1) showing `sheet`, in percent (10 to 400).
    Zoom { workbook: u64, window: u32, sheet: calc_value::SheetId, percent: u16 },
    /// Scroll window `window` showing `sheet` so that `row` and `column` (1-based) are its top left cell.
    Scroll { workbook: u64, window: u32, sheet: calc_value::SheetId, row: u32, column: u32 },
    /// Make `sheet` the active sheet of window `window` (the workbook's first is 1), with the selection it last held
    /// there (A1 when it never held one). A sheet that is hidden is refused; the active sheet already is a no-op.
    Activate { workbook: u64, window: u32, sheet: calc_value::SheetId },
    /// Freeze `rows` and `columns` of `sheet` (both 0 removes the freeze); the sheet's scroll position is reset.
    Freeze { workbook: u64, sheet: calc_value::SheetId, rows: u32, columns: u32 },
}

impl ViewCommand {
    fn workbook(&self) -> u64 {
        match self {
            ViewCommand::Select { workbook, .. }
            | ViewCommand::Zoom { workbook, .. }
            | ViewCommand::Scroll { workbook, .. }
            | ViewCommand::Activate { workbook, .. }
            | ViewCommand::Freeze { workbook, .. } => *workbook,
        }
    }
}

/// An open workbook, seen from another one.
pub(crate) struct OpenBook {
    pub(crate) id: u64,
    runtime: Rc<HostRuntime>,
}

impl OpenBook {
    /// What `see` finds in the workbook. A running macro or event may hold its session; then it is what that one lends.
    /// `None` while a change of the workbook is under way.
    pub(crate) fn look<T>(&self, see: impl FnOnce(&crate::HostSession) -> T) -> Option<T> {
        if let Some(session) = self.runtime.session_of(self.id)
            && let Ok(session) = session.try_borrow()
        {
            return Some(see(&session));
        }
        self.lent(|session| see(session))
    }

    /// The same, for a change.
    pub(crate) fn change<T>(&self, make: impl FnOnce(&mut crate::HostSession) -> T) -> Option<T> {
        if let Some(session) = self.runtime.session_of(self.id)
            && let Ok(mut session) = session.try_borrow_mut()
        {
            return Some(make(&mut session));
        }
        self.lent(make)
    }

    fn lent<T>(&self, make: impl FnOnce(&mut crate::HostSession) -> T) -> Option<T> {
        let (mut make, mut made) = (Some(make), None);
        for book in self.runtime.live_automations().iter().filter(|book| book.book_identity().is_ok_and(|id| id == self.id)) {
            let lent = book.with_loaned_session(&mut |session| {
                made = make.take().map(|make| make(session));
                Ok(())
            });
            if lent.is_some() {
                break;
            }
        }
        made
    }
}

impl HostRuntime {
    /// Hold a shared handle to workbook `workbook`'s session, so runtime commands can reach it.
    pub(crate) fn adopt_session(&self, workbook: u64, session: Rc<RefCell<crate::HostSession>>) {
        // A workbook is a domain member from the moment the runtime holds its session. Busy (a domain
        // calculation in progress) cannot happen on the thread that is adopting.
        // It publishes its project to the other open workbooks and reads theirs (dc-snz.9).
        if let Ok(held) = session.try_borrow() {
            held.join_open_books(self.open_providers.clone(), workbook);
        }
        let _ = self.domain.borrow_mut().insert_shared(crate::DomainWorkbookId::of_book(workbook), session);
    }

    /// Adopt `session` and issue its workbook identity (dc-iwwzy, review 2026-12-02 F2): the identity every scope of
    /// the session (a page, a VBA project, a COM client) shares, so none of them picks a key. The session's selection
    /// and view cells become window 1's, and its application cells the runtime's, at adoption.
    pub fn adopt(&self, session: Rc<RefCell<crate::HostSession>>) -> u64 {
        let id = self.join_scope(&session.borrow().events_identity());
        // However often a session is adopted, it is one scope, which `release_session` gives back.
        let first = self.adopted.borrow_mut().insert(id);
        if !first {
            self.leave_scope(id);
        }
        self.bind_session(id, session);
        id
    }

    /// Bind `session` to workbook `id`, an identity a scope of it already holds (a VBA project's): its events,
    /// screen-updating and default-path switches become the runtime's, and its selection and view cells window 1's.
    pub fn bind_session(&self, id: u64, session: Rc<RefCell<crate::HostSession>>) {
        self.settle_region(&session);
        {
            let held = session.borrow();
            held.share_events_switch(self.app.enable_events.clone());
            held.share_screen_updating(self.app.screen_updating.clone());
            held.share_multithreaded(self.app.multithreaded.clone());
            held.share_table_typing(self.app.table_typing.clone());
            self.share_calculation_mode(id, &held);
            held.share_default_file_path(self.app.default_file_path.clone());
            held.share_selection(self.windows.selection_cell(super::window_table::WindowId::first(id)));
            held.host().share_view_overrides(self.windows.view_cell(super::window_table::WindowId::first(id)));
            if held.host().options().locale.is_some() {
                self.set_regional_options(held.host().options());
            }
        }
        self.adopt_session(id, session);
    }

    /// The first workbook opened sets the application's calculation mode; the others follow it (dc-6jt0v). The empty
    /// workbook the application starts with gives way to a file while nobody has used it. A new workbook made later
    /// never does, and one made when none is open takes the mode the last one left (Excel 16.0.20729, dc-r6wjb).
    fn share_calculation_mode(&self, id: u64, held: &crate::HostSession) {
        // A file that a browser opened has a name with an extension and no known place.
        let used = |session: &crate::HostSession| {
            session.file_location().is_some()
                || !session.is_saved()
                || crate::automation::books::has_file_extension(session.file_full_name())
        };
        let (mode, last) = (&self.app.calculation, &self.app.last_calculation);
        let first = mode.get().is_none() && last.get().is_none();
        if first && !used(held) {
            self.app.started_with.set(Some(id));
        } else if self.app.started_with.get() == Some(id) {
            // Another workbook took its place.
            self.app.started_with.set(None);
        }
        let started = self.app.started_with.get().map(crate::DomainWorkbookId::of_book);
        let kept = self.workbooks_beside(id).into_iter().any(|(other, session)| {
            started != Some(other) || session.try_borrow().map_or(true, |session| used(&session))
        });
        if !kept && used(held) || first {
            mode.set(Some(held.host().calc_mode()));
        } else if mode.get().is_none() {
            mode.set(last.get());
        }
        held.host().application_mode.replace(mode.clone());
    }

    /// The sessions of the open workbooks but `id`.
    fn sessions_beside(&self, id: u64) -> Vec<Rc<RefCell<crate::HostSession>>> {
        self.workbooks_beside(id).into_iter().map(|(_, session)| session).collect()
    }

    /// The open workbooks but `id`, each with its session.
    pub(crate) fn workbooks_beside(&self, id: u64) -> Vec<(crate::DomainWorkbookId, Rc<RefCell<crate::HostSession>>)> {
        let domain = self.domain.borrow();
        let own = crate::DomainWorkbookId::of_book(id);
        let others = domain.workbook_ids().filter(|other| *other != own);
        others.filter_map(|other| Some((other, domain.shared(other)?))).collect()
    }

    /// The open workbooks in the order in which they opened, also those that no macro has reached yet, which
    /// [`Self::open_workbook_ids`] leaves out.
    pub(crate) fn held_workbook_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self.domain.borrow().workbook_ids().map(crate::DomainWorkbookId::get).collect();
        ids.extend(self.open_workbook_ids());
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// The sessions of all open workbooks.
    pub(crate) fn sessions(&self) -> Vec<Rc<RefCell<crate::HostSession>>> {
        let domain = self.domain.borrow();
        domain.workbook_ids().filter_map(|id| domain.shared(id)).collect()
    }

    /// The open workbooks but `own`, also those that run a macro now.
    pub(crate) fn open_beside(self: &Rc<Self>, own: Option<u64>) -> Vec<OpenBook> {
        let others = self.held_workbook_ids().into_iter().filter(|id| Some(*id) != own);
        others.map(|id| OpenBook { id, runtime: self.clone() }).collect()
    }

    /// Gives the workbooks beside `id` what an application command gave that one: `Application.Calculate` and its Full
    /// forms (ww22), or `Application.Calculation`. Each is calculated to its end, or until an outside answer is
    /// waited for; one that a running macro holds is left to it. `clock` is the time their formulas read.
    pub fn calculate_beside(&self, id: u64, command: &crate::SkinIntent, clock: Option<f64>) {
        self.calculate_those_beside(id, command, clock, |_| true);
    }

    /// [`Self::calculate_beside`] for a Calculate Now that the workbook `id` was asked for while the one before still
    /// waited there, which makes one calculation of the two. The others have calculated for that one before, and do so
    /// again only where something changed since, so that all workbooks calculate equally often.
    pub fn calculate_changed_beside(&self, id: u64, command: &crate::SkinIntent, clock: Option<f64>) {
        self.calculate_those_beside(id, command, clock, crate::HostState::changed_since_calculation);
    }

    fn calculate_those_beside(
        &self,
        id: u64,
        command: &crate::SkinIntent,
        clock: Option<f64>,
        takes: impl Fn(&crate::HostState) -> bool,
    ) {
        for session in self.sessions_beside(id) {
            let Ok(mut session) = session.try_borrow_mut() else { continue };
            if !takes(session.host()) {
                continue;
            }
            if clock.is_some() {
                session.set_clock(clock);
            }
            session.dispatch(command.clone());
            while session.has_pending_calculation() {
                session.advance_calculation();
            }
        }
    }

    /// The options a workbook this application makes or opens itself (a macro's `Workbooks.Add` or
    /// `Workbooks.Open`, an add-in) starts with. Excel has one set of regional settings for the application,
    /// so they are those of the workbook last bound with a locale.
    pub fn regional_options(&self) -> crate::HostOptions {
        self.app.regional.borrow().clone()
    }

    /// Whether macros and add-ins may read and change macro code (`Workbook.VBProject`): off until a person allows it, as
    /// Excel's "Trust access to the VBA project object model". Guarded macros never may.
    pub fn set_macro_code_access(&self, allowed: bool) {
        self.app.macro_code_access.set(allowed);
    }

    /// Whether [`Self::set_macro_code_access`] allowed it.
    pub fn macro_code_access(&self) -> bool {
        self.app.macro_code_access.get()
    }

    /// Set the regional settings before any workbook is open, for a host that loads add-ins first.
    pub fn set_regional_options(&self, options: &crate::HostOptions) {
        let mut own = options.regional();
        own.locale = self.region_in_use(own.locale);
        self.app.regional.replace(own);
    }

    /// Whose processor's last bits the application's workbooks have, never [`Processor::Default`] (dc-vnkxi).
    pub fn processor(&self) -> Processor {
        Processor::in_use(&self.app.regional.borrow().numeric)
    }

    /// Calculate as `processor` in every workbook of the application, open now or opened later. The formulas of the
    /// open ones are asked for again; a session that is in use at the moment (a macro's, a page's) is left to the
    /// caller that holds it, whose identities the answer gives.
    pub fn set_processor(&self, processor: Processor) -> Result<Vec<u64>, ProcessorUnavailable> {
        let numeric = processor.numeric_mode()?;
        self.app.regional.borrow_mut().numeric = numeric.clone();
        Ok(self.tell_workbooks(|| crate::SessionCommand::SetNumericMode(numeric.clone())))
    }

    /// The version of Excel whose answers the application's workbooks give.
    pub fn excel_version(&self) -> calc_func::ExcelVersion {
        self.app.regional.borrow().excel_version
    }

    /// Answer as `version` of Excel in every workbook of the application, as [`HostRuntime::set_processor`] does for
    /// a processor.
    pub fn set_excel_version(&self, version: calc_func::ExcelVersion) -> Vec<u64> {
        self.app.regional.borrow_mut().excel_version = version;
        self.tell_workbooks(|| crate::SessionCommand::SetExcelVersion(version))
    }

    /// Gives every open workbook a command, except those whose session is in use, whose identities it answers.
    fn tell_workbooks(&self, command: impl Fn() -> crate::SessionCommand) -> Vec<u64> {
        let mut in_use = Vec::new();
        for id in self.open_workbook_ids() {
            let Some(session) = self.session_of(id) else { continue };
            match session.try_borrow_mut() {
                Ok(mut session) => {
                    session.execute(command());
                }
                Err(_) => in_use.push(id),
            }
        }
        in_use
    }

    /// The shared session of workbook `workbook`, for a face that attaches to it (the skin host, HOST_LAYERS 4.10).
    pub fn session_of(&self, workbook: u64) -> Option<Rc<RefCell<crate::HostSession>>> {
        self.domain.borrow().shared(crate::DomainWorkbookId::of_book(workbook))
    }

    /// Put `opened` in the place of workbook `id`'s session: a view opened another file in the workbook it shows.
    /// Every caller of the workbook (the page, a COM client) keeps its handle and the workbook's identity; its
    /// windows start as the opened file leaves them. False when the runtime holds no such workbook.
    pub fn replace_session(&self, id: u64, mut opened: crate::HostSession) -> bool {
        let Some(session) = self.session_of(id) else { return false };
        opened.workbook_events.identity = session.borrow().events_identity();
        self.open_providers.withdraw(id);
        self.windows.forget(id);
        self.reset_addin_presentation(id, opened.host().loaded().spreadsheet_format());
        let replaced = session.replace(opened);
        self.bind_session(id, session);
        drop(replaced);
        true
    }

    /// `Application.DisplayAlerts`: false when a caller asked the application not to ask the person
    /// (closing a changed workbook then discards its changes, as Excel's `Quit` does).
    pub fn display_alerts(&self) -> bool {
        self.app.display_alerts.get()
    }

    /// This program ends when a macro calls `Application.Quit`, and closes the window of a workbook whose own macro
    /// closes it: it looks at [`Self::take_quit`] and [`Self::take_close`]. A page can't end, so
    /// there `Quit` stays a refusal.
    pub fn let_macros_quit(&self) {
        self.app.can_quit.set(true);
    }

    /// `Application.Quit` of a macro. As in Excel the macro goes on, and the program ends after it. `ask` is whether the
    /// person is asked about changed workbooks. `false` when this program can't end.
    pub fn ask_to_quit(&self, ask: bool) -> bool {
        if self.app.can_quit.get() {
            self.app.quit_asked.set(Some(ask));
        }
        self.app.can_quit.get()
    }

    /// Whether a macro called `Application.Quit` since the last look, and then whether to ask about changed workbooks.
    pub fn take_quit(&self) -> Option<bool> {
        self.app.quit_asked.take()
    }

    /// `Workbook.Close` of the workbook whose macro runs. It closes after the macro. `ask` is whether the person is asked
    /// about its changes. `false` when this program has no window to close.
    pub fn ask_to_close(&self, workbook: u64, ask: bool) -> bool {
        if self.app.can_quit.get() {
            let mut asked = self.app.closes_asked.borrow_mut();
            asked.retain(|(id, _)| *id != workbook);
            asked.push((workbook, ask));
        }
        self.app.can_quit.get()
    }

    /// The next workbook whose own macro closed it, and whether to ask about its changes.
    pub fn take_close(&self) -> Option<(u64, bool)> {
        let mut asked = self.app.closes_asked.borrow_mut();
        (!asked.is_empty()).then(|| asked.remove(0))
    }

    /// This program calls [`crate::automation::WorkbookAutomation::close_for_programs`] between its other work. So an
    /// add-in or another program can close a workbook while it is in use, as in a handler of the workbook's own event.
    pub fn close_for_programs_later(&self) {
        self.app.closes_by_programs.borrow_mut().get_or_insert_default();
    }

    pub(crate) fn closes_for_programs_later(&self) -> bool {
        self.app.closes_by_programs.borrow().is_some()
    }

    /// Whether workbook `id` waits to close.
    pub(crate) fn closes_when_free(&self, id: u64) -> bool {
        self.app.closes_by_programs.borrow().as_ref().is_some_and(|closes| closes.contains(&id))
    }

    /// Workbook `id` closes when nothing uses it any more.
    pub(crate) fn close_when_free(&self, id: u64) {
        let mut closes = self.app.closes_by_programs.borrow_mut();
        let closes = closes.get_or_insert_default();
        if !closes.contains(&id) {
            closes.push(id);
        }
    }

    /// The workbooks of [`Self::close_when_free`] that are free now.
    pub(crate) fn take_free_closes(&self) -> Vec<u64> {
        let free = |id: &mut u64| self.session_of(*id).is_none_or(|session| session.try_borrow_mut().is_ok());
        self.app.closes_by_programs.borrow_mut().as_mut().map_or_else(Vec::new, |closes| closes.extract_if(.., free).collect())
    }

    /// Tell every subscriber that `actor` changed workbook `workbook`'s selection.
    pub fn announce_selection(&self, actor: Actor, workbook: u64) {
        self.publish(actor, super::feed::RuntimeEvent::Selection { workbook, window: 1 });
    }

    /// Stop holding workbook `workbook`'s session (it closed).
    pub fn release_session(&self, workbook: u64) {
        // What it published to the other open workbooks closes with it (dc-snz.9).
        self.open_providers.withdraw(workbook);
        let _ = self.domain.borrow_mut().remove(crate::DomainWorkbookId::of_book(workbook));
        // The workbook's window, selection and view records leave with its session (dc-svebc).
        self.windows.forget(workbook);
        // Its record, which holds the whole document, goes with the last scope (dc-9v55h).
        let adopted = self.adopted.borrow_mut().remove(&workbook);
        if adopted {
            self.leave_scope(workbook);
        }
        if self.domain.borrow().workbook_ids().next().is_none() {
            self.app.last_calculation.set(self.app.calculation.take());
        }
    }

    /// A face's `Select` on the session it holds (the same command as [`ViewCommand::Select`]), returning
    /// the receipt for callers that read its error.
    pub(crate) fn select_on(session: &mut crate::HostSession, selection: Selection) -> crate::IntentReceipt {
        session.dispatch_from(Actor::Face.ingress(), SkinIntent::Select(selection))
    }
    /// Apply a view command to a session the caller already holds: the one place a view command takes
    /// effect. A face running inside a frame (a macro's `Range.Select`, a `Window.Zoom` setter) uses the
    /// loan it holds, which is the child frame of HOST_LAYERS 5.8; [`HostRuntime::execute_view`] borrows the
    /// session itself. The ingress follows from the actor.
    pub fn apply_view(actor: Actor, session: &mut crate::HostSession, command: &ViewCommand) -> Result<(), AutoError> {
        match command {
            ViewCommand::Select { selection, .. } => {
                // `apply_view` acts on the session the caller holds, which shows window 1; other windows go
                // through `execute_view`.
                let receipt = session.dispatch_from(actor.ingress(), SkinIntent::Select(selection.clone()));
                match receipt.error {
                    None => Ok(()),
                    Some(IntentError::UnknownSheet(_)) => {
                        Err(AutoError::excel(1004, "Select method of Range class failed"))
                    }
                    Some(other) => Err(AutoError::excel(1004, other.to_string())),
                }
            }
            ViewCommand::Zoom { window, sheet, percent, .. } => {
                if *window != 1 {
                    return Err(AutoError::excel(1004, "Zoom property of Window class failed"));
                }
                if !(10..=400).contains(percent) {
                    return Err(AutoError::excel(1004, "Zoom property of Window class failed"));
                }
                session.host.set_sheet_zoom(*sheet, *percent);
                Ok(())
            }
            ViewCommand::Scroll { window, sheet, row, column, .. } => {
                if *window != 1 {
                    return Err(AutoError::excel(1004, "Scroll of Window class failed"));
                }
                if !(1..=1_048_576).contains(row) || !(1..=16_384).contains(column) {
                    return Err(AutoError::excel(1004, "Scroll of Window class failed"));
                }
                let frozen = session.host.sheet_view(*sheet).is_some_and(|view| view.frozen.is_some());
                session.host.overrides().borrow_mut().entry(*sheet).or_default().scroll_to(frozen, (*row, *column));
                Ok(())
            }
            ViewCommand::Activate { sheet, .. } => {
                let failed = || AutoError::excel(1004, "Activate method of Worksheet class failed");
                if !crate::automation::WorkbookAutomation::visible_sheet(session, *sheet) {
                    return Err(failed());
                }
                if session.host.model().sheet_by_id(*sheet).is_some_and(|sheet| {
                    sheet.kind() == calc_doc_model::SheetKind::Chart
                }) {
                    session.activate_chart(*sheet);
                    return Ok(());
                }
                let active = crate::automation::WorkbookAutomation::session_active_sheet(session);
                if active == Some(*sheet) {
                    return Ok(());
                }
                let selection = session.selection_on(*sheet);
                match session.dispatch_from(actor.ingress(), SkinIntent::Select(selection)).error {
                    None => Ok(()),
                    Some(_) => Err(failed()),
                }
            }
            ViewCommand::Freeze { sheet, rows, columns, .. } => {
                let receipt = session.execute(crate::SessionCommand::Command(crate::WorkbookCommand::FreezePanes {
                    sheet: *sheet,
                    rows: *rows,
                    columns: *columns,
                }));
                if let Some(error) = receipt.error {
                    return Err(AutoError::not_modelled(format!("Window.FreezePanes: {error:?}"), "dc-o8nc0"));
                }
                if let Some(o) = session.host.overrides().borrow_mut().get_mut(sheet) {
                    o.top_left = None;
                    o.pane_top_left = None;
                }
                Ok(())
            }
        }
    }

    /// Zoom or scroll of a window other than the first: the window table's own per-sheet view cell, which a save
    /// does not write (window 1's is the session's). A window that is not open is refused.
    fn apply_window_view(&self, workbook: u64, number: u32, command: &ViewCommand) -> Result<(), AutoError> {
        let id = crate::runtime::window_table::WindowId { workbook, number };
        if !self.windows.exists(id) {
            return Err(AutoError::excel(1004, "The window is not open"));
        }
        let cell = self.windows.view_cell(id);
        match command {
            ViewCommand::Zoom { sheet, percent, .. } => {
                if !(10..=400).contains(percent) {
                    return Err(AutoError::excel(1004, "Zoom property of Window class failed"));
                }
                let session = self.domain.borrow().shared(crate::DomainWorkbookId::of_book(workbook))
                    .ok_or_else(|| AutoError::excel(1004, "The workbook is not open"))?;
                let held = session.try_borrow().map_err(|_| busy())?;
                let mode = held.host().sheet_view_with(*sheet, &cell).unwrap_or_default().active_mode();
                cell.borrow_mut().entry(*sheet).or_default().zooms.set(mode, *percent);
            }
            ViewCommand::Scroll { sheet, row, column, .. } => {
                if !(1..=1_048_576).contains(row) || !(1..=16_384).contains(column) {
                    return Err(AutoError::excel(1004, "Scroll of Window class failed"));
                }
                let session = self.domain.borrow().shared(crate::DomainWorkbookId::of_book(workbook))
                    .ok_or_else(|| AutoError::excel(1004, "The workbook is not open"))?;
                let frozen = session.try_borrow().map_err(|_| busy())?.host().sheet_view_with(*sheet, &cell)
                    .is_some_and(|view| view.frozen.is_some());
                cell.borrow_mut().entry(*sheet).or_default().scroll_to(frozen, (*row, *column));
            }
            _ => return Err(AutoError::excel(1004, "The command acts on the workbook's first window")),
        }
        Ok(())
    }

    /// Select in a window other than the first: the window table's own selection cell. The areas must be on a
    /// sheet the workbook has; the selection feed names the window, so a page on another window sees nothing.
    fn select_in_window(&self, actor: Actor, workbook: u64, number: u32, selection: &Selection) -> Result<(), AutoError> {
        let id = crate::runtime::window_table::WindowId { workbook, number };
        if !self.windows.exists(id) {
            return Err(AutoError::excel(1004, "The window is not open"));
        }
        let session = self
            .domain
            .borrow()
            .shared(crate::DomainWorkbookId::of_book(workbook))
            .ok_or_else(|| AutoError::excel(1004, "Select method failed: the workbook is not open"))?;
        {
            let held = session.try_borrow().map_err(|_| busy())?;
            let known = |sheet| held.host().sheets().iter().any(|s| s.id() == sheet);
            if selection.areas.iter().any(|area| !known(area.sheet())) || selection.active.is_some_and(|at| !known(at.sheet())) {
                return Err(AutoError::excel(1004, "Select method of Range class failed"));
            }
        }
        let cell = self.windows.selection_cell(id);
        if !cell.borrow_mut().set(selection.clone(), None) {
            return Ok(());
        }
        self.publish(actor, super::feed::RuntimeEvent::Selection { workbook, window: number });
        Ok(())
    }

    /// Activate a sheet in a window other than the first: the window table's selection state moves to the sheet,
    /// keeping the selection the window held on the sheet it leaves. A hidden or unknown sheet, or a window that is
    /// not open, is refused.
    fn activate_in_window(&self, actor: Actor, workbook: u64, number: u32, sheet: calc_value::SheetId) -> Result<(), AutoError> {
        let id = crate::runtime::window_table::WindowId { workbook, number };
        if !self.windows.exists(id) {
            return Err(AutoError::excel(1004, "The window is not open"));
        }
        let session = self
            .domain
            .borrow()
            .shared(crate::DomainWorkbookId::of_book(workbook))
            .ok_or_else(|| AutoError::excel(1004, "Activate method failed: the workbook is not open"))?;
        let held = session.try_borrow().map_err(|_| busy())?;
        self.activate_other_window(actor, id, sheet, &held)
    }

    /// The same operation when an automation caller already holds the workbook session.
    pub(crate) fn activate_other_window(
        &self,
        actor: Actor,
        id: super::window_table::WindowId,
        sheet: calc_value::SheetId,
        held: &crate::HostSession,
    ) -> Result<(), AutoError> {
        let failed = || AutoError::excel(1004, "Activate method of Worksheet class failed");
        if !crate::automation::WorkbookAutomation::visible_sheet(held, sheet) {
            return Err(failed());
        }
        let cell = self.windows.selection_cell(id);
        let mut state = cell.borrow_mut();
        let active = state.sheet().or_else(|| held.host().loaded().active_sheet())
            .or_else(|| held.host().sheets().first().map(|s| s.id()));
        if active == Some(sheet) {
            return Ok(());
        }
        let chart = held.host().model().sheet_by_id(sheet)
            .filter(|entry| entry.kind() == calc_doc_model::SheetKind::Chart)
            .map(calc_doc_model::SheetEntry::id);
        let next = match (chart, state.remembered.get(&sheet)) {
            (Some(_), _) => Selection::default(),
            (None, Some(kept)) => kept.clone(),
            (None, None) => {
                let a1 = calc_value::CellKey::new(sheet, 1, 1).map_err(|_| failed())?;
                Selection { active: Some(a1), areas: vec![calc_value::GridArea::cell(a1)] }
            }
        };
        state.set(next, chart);
        drop(state);
        self.publish(actor, super::feed::RuntimeEvent::Selection { workbook: id.workbook, window: id.number });
        Ok(())
    }

    /// The window numbers workbook `workbook` has, in opening order (1 alone before `NewWindow`).
    pub fn window_numbers(&self, workbook: u64) -> Vec<u32> {
        self.windows.numbers(workbook)
    }

    /// `NewWindow` for a runtime caller (a page, a hosting application): a new window of `workbook`, which becomes its
    /// active one. `None` when the runtime holds no such workbook. Returns the window's number.
    pub fn open_window(&self, workbook: u64) -> Option<u32> {
        let session = self.session_of(workbook)?;
        let mut session = session.try_borrow_mut().ok()?;
        Some(self.open_window_in(workbook, &mut session))
    }

    pub(crate) fn open_window_in(&self, workbook: u64, session: &mut crate::HostSession) -> u32 {
        let previous = self.windows.active(workbook);
        let number = self.windows.open(workbook);
        if self.workbook_is_active(workbook) {
            session.notify_window_switch(previous, number);
        }
        number
    }

    pub(crate) fn activate_window_in(&self, id: super::window_table::WindowId, session: &mut crate::HostSession) {
        let was_active = self.workbook_is_active(id.workbook);
        let previous = self.windows.active(id.workbook);
        self.windows.set_active(id);
        self.activate_workbook(id.workbook);
        if was_active {
            session.notify_window_switch(previous, id.number);
        }
    }

    /// The zoom (percent) and top left cell (row, column; 1-based) window `window` of `workbook` holds for `sheet`;
    /// `None` when the window is not open or the workbook's session is in use. A view nothing set reads 100 and (1, 1).
    /// With frozen panes the cell is that of the part that scrolls.
    pub fn window_view(&self, workbook: u64, window: u32, sheet: calc_value::SheetId) -> Option<(u16, (u32, u32))> {
        let id = crate::runtime::window_table::WindowId { workbook, number: window };
        if !self.windows.exists(id) {
            return None;
        }
        let session = self.domain.borrow().shared(crate::DomainWorkbookId::of_book(workbook))?;
        let held = session.try_borrow().ok()?;
        let view = if window == 1 {
            held.host().sheet_view(sheet)
        } else {
            held.host().sheet_view_with(sheet, &self.windows.view_cell(id))
        }?;
        let first = if view.frozen.is_some() { view.pane_top_left } else { view.top_left };
        Some((view.display_zoom(), first.unwrap_or((1, 1))))
    }

    /// Change the group around the current worksheet without moving its cell selection.
    /// The empty group returns the window to the active worksheet alone.
    pub fn select_worksheets(
        &self,
        actor: Actor,
        workbook: u64,
        window: u32,
        sheets: &[calc_value::SheetId],
    ) -> Result<(), AutoError> {
        let failed = || AutoError::excel(1004, "Select visible worksheets including the active sheet.");
        let id = super::window_table::WindowId { workbook, number: window };
        if !self.windows.exists(id) {
            return Err(failed());
        }
        let session = self.session_of(workbook).ok_or_else(failed)?;
        let held = session.try_borrow().map_err(|_| busy())?;
        let cell = self.windows.selection_cell(id);
        let mut state = cell.borrow_mut();
        let next: std::collections::BTreeSet<_> = sheets.iter().copied().collect();
        if !sheets.is_empty() && (next.len() != sheets.len() || next.len() < 2
            || !state.sheet().is_some_and(|active| next.contains(&active))
            || sheets.iter().any(|&sheet| !held.host().model().sheet_by_id(sheet).is_some_and(|tab| {
                tab.kind() == calc_doc_model::SheetKind::Worksheet && tab.visibility() == calc_doc_model::SheetVisibility::Visible
            })))
        {
            return Err(failed());
        }
        if state.grouped != next {
            state.grouped = next;
            drop(state);
            self.publish(actor, super::feed::RuntimeEvent::Selection { workbook, window });
        }
        Ok(())
    }

    /// The number of the window of `workbook` that `ActiveWindow` answers.
    pub fn active_window(&self, workbook: u64) -> u32 {
        self.windows.active(workbook)
    }

    /// A window's displayed cells as measured by its front end. `None` clears the observation.
    pub fn report_window_visible_range(&self, workbook: u64, window: u32, area: Option<calc_value::GridArea>) {
        if self.domain.borrow().shared(crate::DomainWorkbookId::of_book(workbook)).is_some() {
            let id = crate::runtime::window_table::WindowId { workbook, number: window };
            self.windows.update(id, |record| record.visible_range = area);
        }
    }

    /// Run a view command as `actor`. A workbook the runtime does not hold, or whose session is lent to
    /// running code, is refused (`busy`) and nothing changes.
    pub fn execute_view(&self, actor: Actor, command: ViewCommand) -> Result<(), AutoError> {
        let workbook = command.workbook();
        if matches!(command, ViewCommand::Select { .. }) {
            self.app.selected_drawing.borrow_mut().take();
        }
        if let ViewCommand::Select { window, selection, .. } = &command
            && *window != 1
        {
            return self.select_in_window(actor, workbook, *window, selection);
        }
        if let ViewCommand::Activate { window, sheet, .. } = &command
            && *window != 1
        {
            return self.activate_in_window(actor, workbook, *window, *sheet);
        }
        if let ViewCommand::Zoom { window, .. } | ViewCommand::Scroll { window, .. } = &command
            && *window != 1
        {
            return self.apply_window_view(workbook, *window, &command);
        }
        let session = self
            .domain
            .borrow()
            .shared(crate::DomainWorkbookId::of_book(workbook))
            .ok_or_else(|| AutoError::excel(1004, "Select method failed: the workbook is not open"))?;
        let run = |held: &mut crate::HostSession| -> Result<bool, AutoError> {
            let before = held.selection().clone();
            let chart = held.active_chart();
            held.acting_for(actor == Actor::User, |held| Self::apply_view(actor, held, &command))?;
            Ok(matches!(command, ViewCommand::Select { .. })
                || (matches!(command, ViewCommand::Activate { .. })
                    && (held.selection() != before || held.active_chart() != chart)))
        };
        let automations = self.live_automations();
        let selection_changed = match session.try_borrow_mut() {
            Ok(mut held) => run(&mut held)?,
            Err(_) => {
                // The session is lent to a handler that is running now. A command the handler issues on its own
                // workbook runs on the loan it holds; anything else stays refused.
                let mut changed = false;
                let mut served = None;
                for automation in automations.iter().filter(|a| a.book_identity().is_ok_and(|id| id == workbook)) {
                    served = automation.with_loaned_session(&mut |held| {
                        changed = run(held)?;
                        automation.session_changed(held);
                        Ok(())
                    });
                    if served.is_some() {
                        break;
                    }
                }
                served.ok_or_else(busy)??;
                changed
            }
        };
        if selection_changed {
            self.announce_selection(actor, workbook);
        }
        if session.try_borrow().is_err() {
            return Ok(());
        }
        // Bring the object model's snapshot of the workbook up to date.
        let held = session.try_borrow().map_err(|_| busy())?;
        for automation in automations {
            if automation.book_identity().is_ok_and(|id| id == workbook) {
                automation.session_changed(&held);
            }
        }
        Ok(())
    }
}

//! The workbook a window shows, of the several that are open (dc-o1yy3): View, Switch Windows, and a macro or add-in that
//! activates, opens or closes a workbook. The window has one workbook on show. What it knows about the others, beyond
//! what their sessions hold themselves (cells, selection, undo), waits on the [`Shelf`] until they come back.

use crate::macros::MacroSession;
use crate::own_windows::OwnWindows;
use crate::workbook_choices::ChoiceForFile;
use crate::{FileOrigin, SkinHost, State, agent, comparison, invalid, proposal, snapshot, surfaces};
use calc_host::{HostSession, SpreadsheetFormat};
use calc_skin::{MacroSecurity, OpenWorkbook, OpenWorkbooks, ProposalId, Refusal, SelectionCause, Stamp, WorkbookId};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

/// The workbooks this window has shown before, by the runtime's identity.
#[derive(Default)]
pub(crate) struct Shelf {
    held: BTreeMap<u64, Held>,
    shows: Shows,
    /// Counts the changes of the program's add-in functions and RTD client, which a workbook takes in as it is shown.
    functions: u64,
    /// The `functions` that the workbook on show has.
    given: u64,
    /// The empty workbook that stands there because nothing else was open. A file that opens takes its place while
    /// nobody has used it, as in Excel.
    starter: Option<u64>,
    /// The workbook as this window got it, until the program asks.
    opened: Option<(String, Vec<u8>)>,
}

/// Which of the open workbooks a window shows.
#[derive(Default)]
enum Shows {
    /// Its one workbook; the window knows of no other.
    #[default]
    Own,
    /// Whichever is the application's active one.
    Active,
    /// Its own, while the other open workbooks have windows of theirs.
    Beside(Rc<OwnWindows>),
}

/// Where a workbook that a person opens goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// In the place of the workbook on show.
    Shown,
    /// In the place of this open workbook: the same file, unchanged.
    Of(u64),
    Beside,
}

/// A workbook that a person opened, on its way into the window.
pub(crate) struct Opened {
    clock: Option<Rc<calc_host::ModelClock>>,
    choice: ChoiceForFile,
    origin: FileOrigin,
    /// Its name and content, for a window of its own.
    file: Option<(String, Vec<u8>)>,
}

/// What the window knows about a workbook that is not on show.
pub(crate) struct Held {
    opened_at: Stamp,
    saved_at: Stamp,
    journaled: calc_skin::Revision,
    pub(crate) save_format: Option<SpreadsheetFormat>,
    baseline: Option<comparison::Baseline>,
    proposals: BTreeMap<ProposalId, proposal::StagedProposal>,
    chat: agent::Chat,
    clock: Option<Rc<calc_host::ModelClock>>,
    macros: MacroSession,
    /// The macro level its project runs at.
    level: MacroSecurity,
    given: u64,
}

impl Held {
    /// Whether the workbook has changes that [`HostSession::is_saved`] does not know of.
    pub(crate) fn changed(&self, session: &HostSession) -> bool {
        self.macros.edited || session.host().skin_stamp().model != self.saved_at.model
    }
}

impl Shelf {
    /// The program's add-in functions or RTD client changed, and the workbook on show has them.
    pub(crate) fn new_functions(&mut self) {
        self.functions += 1;
        self.given = self.functions;
    }

    /// Counts the changes of the program's functions.
    pub(crate) fn functions(&self) -> u64 {
        self.functions
    }

    /// The window shows whichever workbook is the application's active one.
    pub(crate) fn follows(&self) -> bool {
        matches!(self.shows, Shows::Active)
    }

    /// The window knows of the other open workbooks, and one that opens goes beside them.
    pub(crate) fn knows_others(&self) -> bool {
        !matches!(self.shows, Shows::Own)
    }

    pub(crate) fn siblings(&self) -> Option<Rc<OwnWindows>> {
        match &self.shows {
            Shows::Beside(siblings) => Some(siblings.clone()),
            Shows::Own | Shows::Active => None,
        }
    }

    pub(crate) fn keep_to_own_window(&mut self, siblings: Rc<OwnWindows>) {
        self.shows = Shows::Beside(siblings);
        // What the program has loaded by now is new to this window's workbook.
        self.functions += 1;
    }

    pub(crate) fn keep_opened(&mut self, opened: Option<(String, Vec<u8>)>) {
        self.opened = opened;
    }

    pub(crate) fn has_opened(&self) -> bool {
        self.opened.is_some()
    }

    pub(crate) fn take_opened(&mut self) -> Option<(String, Vec<u8>)> {
        self.opened.take()
    }

    pub(crate) fn of(&self, id: u64) -> Option<&Held> {
        self.held.get(&id)
    }

    /// Workbook `id` was saved while it was not on show.
    pub(crate) fn saved(&mut self, id: u64, session: &HostSession, format: Option<SpreadsheetFormat>) {
        if let Some(held) = self.held.get_mut(&id) {
            held.saved_at = session.host().skin_stamp();
            held.save_format = format.or(held.save_format);
            held.macros.edited = false;
        }
    }
}

impl SkinHost {
    /// From now on this window shows the application's active workbook, whoever activates it: the person, a macro, an
    /// add-in or a COM client. The one on show is made the active one first. For the program's one window.
    pub fn follow_active_workbook(&self) {
        let mut state = self.state.borrow_mut();
        state.shelf.shows = Shows::Active;
        state.runtime.activate_workbook(state.workbook);
        state.take_as_starter();
    }

    /// The runtime's identity of the workbook on show; `None` while a request is being served.
    pub fn shown_workbook(&self) -> Option<u64> {
        Some(self.state.try_borrow().ok()?.workbook)
    }

    /// Closes the workbook on show without saving it and shows the one that was active before it. The program has asked
    /// about its changes. Fails for the only open workbook, which closes with its window.
    pub fn close_shown_workbook(&self) -> Result<(), Refusal> {
        let mut state = self.state.try_borrow_mut().map_err(|_| invalid("The workbook is busy."))?;
        let shown = state.stamp().workbook;
        state.close_workbook(shown)
    }

    /// Whether the window has shown workbook `id` and may show it again.
    pub fn keeps_workbook(&self, id: u64) -> bool {
        self.state.try_borrow().is_ok_and(|state| state.shelf.held.contains_key(&id))
    }
}

impl State {
    /// The open workbooks a person can see, in opening order: no add-ins and no hidden ones.
    pub(crate) fn open_workbooks(&self) -> Vec<u64> {
        let mut open = self.runtime.open_workbook_ids();
        // A workbook without macros may not be registered with the application's object model.
        open.extend(self.shelf.held.keys().copied().chain([self.workbook]));
        open.extend(self.shelf.siblings().map(|windows| windows.workbooks()).unwrap_or_default());
        open.sort_unstable();
        open.dedup();
        open.retain(|id| *id == self.workbook || !self.runtime.is_addin(*id) && self.runtime.session_of(*id).is_some());
        open
    }

    /// The workbooks that View, Switch Windows lists.
    pub(crate) fn window_list(&self) -> OpenWorkbooks {
        let of = |id: u64| {
            if id == self.workbook {
                return Some(self.own_entry());
            }
            if let Some(entry) = self.shelf.siblings().and_then(|windows| windows.showing(id, |other| {
                other.session.try_borrow().is_ok().then(|| other.own_entry())
            })) {
                return entry;
            }
            // One that a running macro holds is listed again when the macro lets go.
            self.runtime.session_of(id)?.try_borrow().ok()
                .map(|session| entry(&session, self.shelf.of(id).is_some_and(|held| held.changed(&session))))
        };
        let workbooks = match self.shelf.knows_others() {
            true => self.open_workbooks().into_iter().filter_map(of).collect(),
            false => vec![self.own_entry()],
        };
        OpenWorkbooks { workbooks, shown: self.stamp().workbook }
    }

    /// The open workbooks beside the one on show that still calculate.
    pub(crate) fn calculating_beside(&self) -> Option<Rc<RefCell<HostSession>>> {
        if !self.shelf.follows() {
            return None;
        }
        let others = self.open_workbooks().into_iter().filter(|id| *id != self.workbook);
        others.filter_map(|id| self.runtime.session_of(id))
            .find(|session| session.try_borrow_mut().is_ok_and(|session| session.has_pending_calculation()))
    }

    pub(crate) fn own_entry(&self) -> OpenWorkbook {
        let session = self.session();
        entry(&session, self.macros.edited || session.host().skin_stamp().model != self.saved_at.model)
    }

    /// Code saved open workbook `id` or set whether it counts as saved: what the window shows of it is told anew.
    pub(crate) fn saved_by_code(&mut self, id: u64) {
        let Some(session) = self.runtime.session_of(id) else { return };
        let Ok(session) = session.try_borrow() else { return };
        // What changed since the save is still to be saved.
        if session.is_saved() {
            let format = session.file_location().and_then(crate::file::format_of);
            if id == self.workbook {
                self.saved_at = session.host().skin_stamp();
                self.macros.edited = false;
                self.save_format = format.or(self.save_format);
            } else {
                self.shelf.saved(id, &session, format);
            }
        }
        self.save_revision += 1;
    }

    /// The person picks an open workbook to be shown.
    pub(crate) fn switch_to(&mut self, workbook: WorkbookId) -> Result<(), Refusal> {
        if self.stamp().workbook == workbook {
            return Ok(());
        }
        self.go_to(self.open_id(workbook)?)
    }

    /// The runtime's identity of open workbook `workbook`, in a window that shows any of them.
    fn open_id(&self, workbook: WorkbookId) -> Result<u64, Refusal> {
        let is = |id: &u64| self.runtime.session_of(*id).is_some_and(|session| {
            session.try_borrow().is_ok_and(|session| session.host().skin_stamp().workbook == workbook)
        });
        self.open_workbooks().into_iter().find(is).filter(|_| self.shelf.knows_others())
            .ok_or_else(|| invalid("This workbook is no longer open."))
    }

    pub(crate) fn go_to(&mut self, id: u64) -> Result<(), Refusal> {
        self.no_macro_waits()?;
        self.runtime.switch_workbook(id);
        self.follow_active_workbook();
        Ok(())
    }

    pub(crate) fn no_macro_waits(&self) -> Result<(), Refusal> {
        if self.waiting_macro.is_some() || self.runtime.macro_waits() {
            return Err(invalid("A macro is running."));
        }
        Ok(())
    }

    /// The workbook on show is the one a file replaces, when it is new, empty and unused.
    pub(crate) fn take_as_starter(&mut self) {
        let own = self.own_entry();
        let new = !own.unsaved && !own.name.contains('.') && self.session().file_location().is_none();
        self.shelf.starter = new.then_some(self.workbook);
    }

    /// Where the workbook `name` goes that a person opens. Excel has no two open workbooks with one name.
    pub(crate) fn place_for(&self, name: &str, bytes: &[u8]) -> Result<Place, Refusal> {
        if !self.shelf.knows_others() {
            return Ok(Place::Shown);
        }
        self.no_macro_waits()?;
        let place = self.macros.file_place(name, bytes);
        for id in self.open_workbooks() {
            let Some(session) = self.runtime.session_of(id) else { continue };
            let Ok(session) = session.try_borrow() else { continue };
            let held = self.shelf.of(id);
            let entry = match held {
                Some(held) => entry(&session, held.changed(&session)),
                None if id == self.workbook => self.own_entry(),
                None => entry(&session, false),
            };
            if !entry.name.eq_ignore_ascii_case(name) {
                continue;
            }
            if place.zip(session.file_location()).is_some_and(|(new, open)| !new.eq_ignore_ascii_case(open)) {
                return Err(invalid(&format!("Another workbook with the name {name} is open. Close it first.")));
            }
            if self.shelf.siblings().is_some() && id != self.workbook {
                // Its window comes forward, as it is.
                return Ok(Place::Of(id));
            }
            if entry.unsaved {
                return Err(invalid(&format!("{name} is already open and has changes. Close it first to open the file again.")));
            }
            return Ok(if id == self.workbook { Place::Shown } else { Place::Of(id) });
        }
        let new = name == format!("Book{}", self.new_books);
        let gives_way = !new && self.shelf.starter == Some(self.workbook) && !self.own_entry().unsaved;
        Ok(if gives_way { Place::Shown } else { Place::Beside })
    }

    /// A workbook that a person opened comes on show beside the others.
    pub(crate) fn show_opened(
        &mut self,
        session: HostSession,
        clock: Option<Rc<calc_host::ModelClock>>,
        choice: ChoiceForFile,
        origin: FileOrigin,
        file: (String, Vec<u8>),
    ) -> surfaces::Settled {
        let tell = self.macros.desktop() && !session.host().loaded().has_vba_project();
        let session = Rc::new(RefCell::new(session));
        let id = self.runtime.adopt(session.clone());
        // Whoever hears of it can read it at once.
        self.scope_of_opened(id, &session);
        let mut opened = Opened { clock, choice, origin, file: None };
        if let Some(windows) = self.shelf.siblings() {
            opened.file = Some(file);
            // The program makes its window, and the workbook's macros start with that.
            windows.hand_over(id, opened);
            self.runtime.person_opened(id, tell);
            return Vec::new();
        }
        self.runtime.person_opened(id, tell);
        self.show(id, Some(opened))
    }

    /// Whether an empty workbook takes the place of `workbook` when it closes: it is the only one this window can show.
    pub(crate) fn closes_last(&self, workbook: WorkbookId) -> bool {
        self.stamp().workbook == workbook
            && (self.shelf.siblings().is_some() || self.shelf.follows() && self.open_workbooks().len() == 1)
    }

    /// Closes an open workbook without saving it, as a person agreed to.
    pub(crate) fn close_workbook(&mut self, workbook: WorkbookId) -> Result<(), Refusal> {
        self.no_macro_waits()?;
        let (closes, open) = (self.open_id(workbook)?, self.open_workbooks());
        if closes == self.workbook {
            let next = self.runtime.workbook_before(closes, |id| open.contains(&id))
                .or_else(|| open.iter().copied().rev().find(|id| *id != closes))
                .ok_or_else(|| invalid("This is the only open workbook."))?;
            self.go_to(next)?;
            if self.workbook != next {
                return Err(invalid("A macro is using the other open workbook."));
            }
        }
        self.runtime.detach_workbook(closes);
        drop(self.shelf.held.remove(&closes));
        if open.len() == 2 {
            self.take_as_starter();
        }
        // The list of open workbooks is another one.
        self.save_revision += 1;
        Ok(())
    }

    /// The workbook this window should show now, when that is not the one it shows.
    pub(crate) fn should_show(&self) -> Option<u64> {
        // A macro that waits belongs to the workbook on show; the window goes along when it ends.
        if !self.shelf.follows() || self.waiting_macro.is_some() || self.runtime.macro_waits() {
            return None;
        }
        let open = |id: &u64| self.runtime.session_of(*id).is_some_and(|session| session.try_borrow_mut().is_ok());
        let active = self.runtime.active_workbook().filter(open);
        if self.runtime.session_of(self.workbook).is_some() {
            return active.filter(|id| *id != self.workbook);
        }
        // The one on show has closed. The last one stays to be looked at: there is no window without a workbook.
        active.or_else(|| self.shelf.held.keys().copied().rev().find(open)).filter(|id| *id != self.workbook)
    }

    /// Shows the application's active workbook, when the window goes along with it.
    pub(crate) fn follow_active_workbook(&mut self) {
        let Some(id) = self.should_show() else { return };
        let settled = self.show(id, None);
        // What waited for an answer on the workbook that left is told once the state is free.
        self.surface_settled.extend(settled);
    }

    /// The workbooks whose links this window keeps up: the one on show, and in a program with one window the others too, because
    /// a link can go through them.
    fn keeps_links(&self) -> impl Iterator<Item = Rc<RefCell<HostSession>>> + '_ {
        let others = if self.shelf.follows() { self.open_workbooks() } else { Vec::new() };
        let others = others.into_iter().filter(|id| *id != self.workbook);
        others.chain([self.workbook]).filter_map(|id| self.runtime.session_of(id))
    }

    /// Whether a workbook that a link leads to changed since, so that the next frame has something to take in. Nothing else
    /// tells the window: Undo in another one calculates nothing.
    pub(crate) fn links_behind(&self) -> bool {
        self.keeps_links().any(|session| session.try_borrow().is_ok_and(|session| session.links_behind()))
    }

    /// Takes in what the open workbooks show that links lead to (dc-z273c), and has what reads it calculated.
    pub(crate) fn follow_linked_books(&mut self) {
        for session in self.keeps_links() {
            let Ok(mut session) = session.try_borrow_mut() else { continue };
            if session.links_behind() && session.follow_links() && session.host().calc_mode() != calc_host::CalcMode::Manual {
                session.dispatch(calc_host::SkinIntent::Calculate {
                    scope: calc_host::CalcScope::Workbook,
                    selection: calc_host::EvalSelection::DirtyAndVolatile,
                });
            }
        }
    }

    /// Puts open workbook `id` on show and sets aside what the window knows of the one that leaves.
    fn show(&mut self, id: u64, opened: Option<Opened>) -> surfaces::Settled {
        let Some(session) = self.runtime.session_of(id) else { return Vec::new() };
        let left = self.workbook;
        // The panes close with the workbook, and listen to it no longer.
        for pane in std::mem::take(&mut self.panes).into_values() {
            pane.detach(&self.session);
        }
        let held = self.shelf.held.remove(&id);
        let first = held.is_none();
        let stamp = {
            let mut session = session.borrow_mut();
            if first {
                session.observe_result_differences();
                session.set_observation_clock(snapshot::captured_unix_ms);
                session.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
                session.select_default();
            }
            session.host().skin_stamp()
        };
        let project = self.runtime.project_of(id).and_then(|project| project.downcast().ok());
        let mut now = held.unwrap_or_else(|| Held {
            opened_at: stamp,
            saved_at: stamp,
            journaled: stamp.model,
            save_format: None,
            baseline: None,
            proposals: BTreeMap::new(),
            chat: Default::default(),
            clock: None,
            macros: Default::default(),
            level: MacroSecurity::Off,
            given: 0,
        });
        let macros = (!first).then(|| std::mem::take(&mut now.macros));
        let chat = std::mem::take(&mut now.chat);
        let ran_at = now.level;
        let level = self.macros.mode();
        let leaving = Held {
            opened_at: std::mem::replace(&mut self.opened_at, now.opened_at),
            saved_at: std::mem::replace(&mut self.saved_at, now.saved_at),
            journaled: std::mem::replace(&mut self.journaled, now.journaled),
            save_format: std::mem::replace(&mut self.save_format, now.save_format),
            baseline: std::mem::replace(&mut self.baseline, now.baseline),
            proposals: std::mem::replace(&mut self.proposals, now.proposals),
            chat: self.chat.change_workbook((!first).then_some(chat)),
            clock: std::mem::replace(&mut self.clock, now.clock),
            macros: self.macros.change_workbook(macros),
            level,
            given: std::mem::replace(&mut self.shelf.given, now.given),
        };
        self.session = session;
        self.workbook = id;
        if self.runtime.session_of(left).is_some() {
            self.shelf.held.insert(left, leaving);
        } else {
            drop(leaving);
        }
        // Those that closed meanwhile.
        let runtime = self.runtime.clone();
        self.shelf.held.retain(|id, _| runtime.session_of(*id).is_some());
        if opened.is_some() || first {
            self.take_in(opened, project);
        } else {
            // The default can have changed meanwhile.
            self.follow_level(ran_at);
        }
        self.take_in_functions();
        self.look = None;
        self.proposal_revision += 1;
        self.baseline_revision += 1;
        self.save_revision += 1;
        self.scrolled = None;
        self.touches.clear();
        self.calc_touches.clear();
        self.calculation_changes = None;
        self.execution = None;
        self.iteration = None;
        *self.workbook_census.get_mut() = None;
        *self.dependency_atlas.get_mut() = None;
        self.page_mark = None;
        self.copied_objects = None;
        self.copy_mark = self.runtime.marked_copy();
        self.copy_mark_seq += 1;
        self.controls.due = true;
        self.update_selection(SelectionCause::Open);
        self.surfaces.replace_workbook()
    }

    /// The workbook just came on show for the first time: a person `opened` it, or a macro opened or made it.
    pub(crate) fn take_in(&mut self, opened: Option<Opened>, project: Option<Rc<calc_host_vba::WorkbookEvents>>) {
        let Some(Opened { clock, choice, origin, file }) = opened else { return self.first_shown(project) };
        self.clock = clock;
        self.shelf.opened = file;
        // It opened with the program's functions.
        self.shelf.given = self.shelf.functions;
        self.take_choice(choice);
        self.open_file_macros(origin);
    }

    /// A workbook that a macro opened or made comes on show for the first time: it gets what each workbook opened in
    /// this window has.
    fn first_shown(&mut self, project: Option<Rc<calc_host_vba::WorkbookEvents>>) {
        if let Some(source) = self.wall_clock {
            self.session_mut().set_clock(source());
        }
        self.take_in_opened_by_macro(project);
    }

    /// The default macro security changed: no workbook beside the one on show goes on above its level.
    pub(crate) fn lower_other_workbooks(&mut self) {
        let default = self.macros.policy();
        for id in self.shelf.held.keys().copied().collect::<Vec<_>>() {
            let Some(session) = self.runtime.session_of(id) else { continue };
            let Some(mut held) = self.shelf.held.remove(&id) else { continue };
            let own = held.macros.policy().under(default);
            held.macros.set_policy(own);
            if own.level() < held.level {
                let shown = (std::mem::replace(&mut self.session, session), std::mem::replace(&mut self.workbook, id));
                std::mem::swap(&mut self.macros, &mut held.macros);
                self.end_macros_above_level();
                std::mem::swap(&mut self.macros, &mut held.macros);
                (self.session, self.workbook) = shown;
                held.level = MacroSecurity::Off;
            }
            self.shelf.held.insert(id, held);
        }
    }

    /// The program's add-in functions and RTD client, when they changed since this workbook got them.
    pub(crate) fn take_in_functions(&mut self) {
        if self.shelf.given == self.shelf.functions {
            return;
        }
        self.shelf.given = self.shelf.functions;
        // First: a cell that a function calculates may read live data at once.
        if let Some(connector) = self.rtd_connector.clone() {
            match &self.clock {
                Some(clock) => clock.set_fallback(connector),
                None => { self.session_mut().set_rtd_connector(connector); }
            }
        }
        if let Some(mut functions) = self.external_functions.clone() {
            let added = self.macros.installed_functions().map_or(Ok(()), |own| functions.put_over(&own));
            match added {
                Ok(()) => { self.session_mut().set_user_functions(functions); }
                Err(why) => eprintln!("The add-ins' functions are not in this workbook: {why}"),
            }
        }
    }
}

fn entry(session: &HostSession, changed: bool) -> OpenWorkbook {
    let host = session.host();
    OpenWorkbook {
        workbook: host.skin_stamp().workbook,
        name: host.model().definitions().workbook_name().unwrap_or("Book1").to_owned(),
        unsaved: changed || !session.is_saved(),
    }
}

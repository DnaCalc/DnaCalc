//! The workbook a window shows, of the several that are open (dc-o1yy3): View, Switch Windows, and a macro or add-in that
//! activates, opens or closes a workbook. The window has one workbook on show. What it knows about the others, beyond
//! what their sessions hold themselves (cells, selection, undo), waits on the [`Shelf`] until they come back.

use crate::macros::MacroSession;
use crate::workbook_choices::ChoiceForFile;
use crate::{FileOrigin, SkinHost, State, agent, comparison, invalid, proposal, snapshot, surfaces};
use calc_host::{HostSession, SpreadsheetFormat};
use calc_skin::{MacroSecurity, OpenWorkbook, OpenWorkbooks, ProposalId, Refusal, SelectionCause, Stamp, WorkbookId};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

/// The workbooks this window has shown before, by the runtime's identity.
#[derive(Default)]
pub(crate) struct Shelf {
    held: BTreeMap<u64, Held>,
    /// The window shows whichever workbook is the application's active one.
    follows: bool,
    /// Counts the changes of the program's add-in functions and RTD client, which a workbook takes in as it is shown.
    functions: u64,
    /// The `functions` that the workbook on show has.
    given: u64,
    /// The empty workbook that stands there because nothing else was open. A file that opens takes its place while
    /// nobody has used it, as in Excel.
    starter: Option<u64>,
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
struct Opened {
    clock: Option<Rc<calc_host::ModelClock>>,
    choice: ChoiceForFile,
    origin: FileOrigin,
}

/// What the window knows about a workbook that is not on show.
pub(crate) struct Held {
    opened_at: Stamp,
    saved_at: Stamp,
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

    pub(crate) fn follows(&self) -> bool {
        self.follows
    }

    pub(crate) fn of(&self, id: u64) -> Option<&Held> {
        self.held.get(&id)
    }

    /// Workbook `id` was saved while it was not on show.
    pub(crate) fn saved(&mut self, id: u64, session: &HostSession, format: SpreadsheetFormat) {
        if let Some(held) = self.held.get_mut(&id) {
            held.saved_at = session.host().skin_stamp();
            held.save_format = Some(format);
            held.macros.edited = false;
        }
    }
}

impl SkinHost {
    /// From now on this window shows the application's active workbook, whoever activates it: the person, a macro, an
    /// add-in or a COM client. The one on show is made the active one first. For the program's one window.
    pub fn follow_active_workbook(&self) {
        let mut state = self.state.borrow_mut();
        state.shelf.follows = true;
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
            // One that a running macro holds is listed again when the macro lets go.
            self.runtime.session_of(id)?.try_borrow().ok()
                .map(|session| entry(&session, self.shelf.of(id).is_some_and(|held| held.changed(&session))))
        };
        let workbooks = match self.shelf.follows {
            true => self.open_workbooks().into_iter().filter_map(of).collect(),
            false => vec![self.own_entry()],
        };
        OpenWorkbooks { workbooks, shown: self.stamp().workbook }
    }

    /// The open workbooks beside the one on show that still calculate.
    pub(crate) fn calculating_beside(&self) -> Option<Rc<RefCell<HostSession>>> {
        if !self.shelf.follows {
            return None;
        }
        let others = self.open_workbooks().into_iter().filter(|id| *id != self.workbook);
        others.filter_map(|id| self.runtime.session_of(id))
            .find(|session| session.try_borrow_mut().is_ok_and(|session| session.has_pending_calculation()))
    }

    fn own_entry(&self) -> OpenWorkbook {
        let session = self.session();
        entry(&session, self.macros.edited || session.host().skin_stamp().model != self.saved_at.model)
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
        self.open_workbooks().into_iter().find(is).filter(|_| self.shelf.follows)
            .ok_or_else(|| invalid("This workbook is no longer open."))
    }

    pub(crate) fn go_to(&mut self, id: u64) -> Result<(), Refusal> {
        self.no_macro_waits()?;
        self.runtime.switch_workbook(id);
        self.follow_active_workbook();
        Ok(())
    }

    fn no_macro_waits(&self) -> Result<(), Refusal> {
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
        if !self.shelf.follows {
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
                None => self.own_entry(),
            };
            if !entry.name.eq_ignore_ascii_case(name) {
                continue;
            }
            if place.zip(session.file_location()).is_some_and(|(new, open)| !new.eq_ignore_ascii_case(open)) {
                return Err(invalid(&format!("Another workbook with the name {name} is open. Close it first.")));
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
    ) -> surfaces::Settled {
        let id = self.runtime.adopt(Rc::new(RefCell::new(session)));
        self.runtime.switch_workbook(id);
        self.show(id, Some(Opened { clock, choice, origin }))
    }

    /// Whether `workbook` is the only open one.
    pub(crate) fn closes_last(&self, workbook: WorkbookId) -> bool {
        self.shelf.follows && self.stamp().workbook == workbook && self.open_workbooks().len() == 1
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
        if !self.shelf.follows || self.waiting_macro.is_some() || self.runtime.macro_waits() {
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

    /// Puts open workbook `id` on show and sets aside what the window knows of the one that leaves.
    fn show(&mut self, id: u64, opened: Option<Opened>) -> surfaces::Settled {
        let Some(session) = self.runtime.session_of(id) else { return Vec::new() };
        let left = self.workbook;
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
        if let Some(Opened { clock, choice, origin }) = opened {
            self.clock = clock;
            // It opened with the program's functions.
            self.shelf.given = self.shelf.functions;
            self.take_choice(choice);
            self.open_file_macros(origin);
        } else if first {
            self.first_shown(project);
        } else {
            // The default can have changed meanwhile.
            self.follow_level(ran_at);
        }
        self.take_in_functions();
        self.look = None;
        self.proposal_revision += 1;
        self.baseline_revision += 1;
        self.save_revision += 1;
        self.touches.clear();
        self.calc_touches.clear();
        self.calculation_changes = None;
        self.execution = None;
        self.iteration = None;
        *self.workbook_census.get_mut() = None;
        *self.dependency_atlas.get_mut() = None;
        self.page_mark = None;
        self.copied_objects = None;
        self.copy_mark = self.runtime.marked_copy().filter(|mark| mark.workbook == id);
        self.copy_mark_seq += 1;
        self.controls.due = true;
        self.update_selection(SelectionCause::Open);
        self.surfaces.replace_workbook()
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
    fn take_in_functions(&mut self) {
        if self.shelf.given == self.shelf.functions {
            return;
        }
        self.shelf.given = self.shelf.functions;
        if let Some(mut functions) = self.external_functions.clone() {
            let added = self.macros.installed_functions().map_or(Ok(()), |own| functions.add_from(&own));
            match added {
                Ok(()) => { self.session_mut().set_user_functions(functions); }
                Err(why) => eprintln!("The add-ins' functions are not in this workbook: {why}"),
            }
        }
        if let Some(connector) = self.rtd_connector.clone() {
            match &self.clock {
                Some(clock) => clock.set_fallback(connector),
                None => { self.session_mut().set_rtd_connector(connector); }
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

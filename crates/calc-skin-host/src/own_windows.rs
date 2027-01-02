//! A program that shows each open workbook in a window of its own (dc-o1yy3), as Excel does. Every window has its
//! [`SkinHost`]; a [`OwnWindows`] list lets one name the others' workbooks and hand over a workbook a person opened.
use crate::shown_workbook::Opened;
use crate::{SkinHost, State};
use calc_macro_security::MacroPolicy;
use calc_skin::{Refusal, Revision, SelectionCause, Stamp};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::{Rc, Weak},
};

/// The windows of one program, which it makes once and gives to each of them.
#[derive(Default)]
pub struct OwnWindows {
    states: RefCell<Vec<Weak<RefCell<State>>>>,
    /// The workbooks that a person opened in one of the windows and that have no window yet, by the runtime's identity.
    opened: RefCell<BTreeMap<u64, Opened>>,
    /// The empty workbooks that wait for a window.
    empty: RefCell<Vec<u64>>,
}

impl OwnWindows {
    fn join(&self, state: &Rc<RefCell<State>>) {
        let mut states = self.states.borrow_mut();
        states.retain(|state| state.strong_count() > 0);
        states.push(Rc::downgrade(state));
    }

    /// Reads the window that shows workbook `id`, unless it answers a request now.
    pub(crate) fn showing<R>(&self, id: u64, read: impl FnOnce(&State) -> R) -> Option<R> {
        let state = self.states.borrow().iter().filter_map(Weak::upgrade)
            .find(|state| state.try_borrow().is_ok_and(|state| state.workbook == id))?;
        let state = state.try_borrow().ok()?;
        Some(read(&state))
    }

    /// The workbooks the windows show or wait to show, but for the one that answers a request now.
    pub(crate) fn workbooks(&self) -> Vec<u64> {
        let states = self.states.borrow();
        let shown = states.iter().filter_map(Weak::upgrade).filter_map(|state| Some(state.try_borrow().ok()?.workbook));
        shown.chain(self.opened.borrow().keys().copied()).chain(self.empty.borrow().iter().copied()).collect()
    }

    pub(crate) fn hand_over(&self, id: u64, opened: Opened) {
        self.opened.borrow_mut().insert(id, opened);
    }
}

impl State {
    /// The next free `Book` number of this program, as Excel counts them in one run.
    pub(crate) fn next_book_name(&mut self) -> String {
        let shown = {
            let session = self.session();
            let name = session.host().model().definitions().workbook_name().unwrap_or("Book1");
            let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
            stem.strip_prefix("Book").and_then(|number| number.parse::<u32>().ok()).unwrap_or(0)
        };
        self.new_books = self.new_books.max(shown).saturating_add(1);
        while self.runtime.has_workbook_named(&format!("Book{}", self.new_books)) {
            self.new_books += 1;
        }
        format!("Book{}", self.new_books)
    }

    /// A person's change took the workbook from `before` to `after`. The page's journal has it, but not what the
    /// macros that hear of the change did: a person's change is one revision, and theirs are more.
    pub(crate) fn journals(&mut self, before: Stamp, after: Stamp) {
        let alone = after.model.0 <= before.model.0 + 1;
        if alone && before.workbook == after.workbook && before.model == self.journaled {
            self.journaled = after.model;
        }
    }

    fn copy_as_it_is(&self) -> Option<(String, Vec<u8>)> {
        use calc_host::{SaveFormat, SavePolicy};
        let mut book = self.session_mut();
        let policy = SavePolicy {
            format: SaveFormat::Spreadsheet(book.host().loaded().spreadsheet_format()),
            ..SavePolicy::default()
        };
        let name = book.host().model().definitions().workbook_name().unwrap_or("Book1").to_owned();
        let mut bytes = Vec::new();
        // One that DNA Calc cannot write is not kept for recovery.
        book.save_copy(&policy, &mut bytes).ok()?;
        Some((name, bytes))
    }
}

impl SkinHost {
    /// From now on this is one of `windows`, and keeps the workbook it shows, while each other open workbook has a
    /// window of its own. The program makes a window ([`SkinHost::beside`]) for each of [`SkinHost::without_window`].
    pub fn keep_to_own_window(&self, windows: &Rc<OwnWindows>) {
        windows.join(&self.state);
        let mut state = self.state.borrow_mut();
        state.shelf.keep_to_own_window(windows.clone());
        state.runtime.activate_workbook(state.workbook);
        state.take_as_starter();
    }

    /// The open workbooks that no window shows, in opening order: a person or a macro opened or made them. `None` while
    /// a macro runs or a workbook is in use.
    pub fn without_window(&self) -> Option<Vec<u64>> {
        let state = self.state.try_borrow().ok()?;
        let siblings = state.shelf.siblings()?;
        if state.runtime.macro_waits() {
            return None;
        }
        let shown: Vec<_> = siblings.states.borrow().iter().filter_map(Weak::upgrade)
            .map(|state| state.try_borrow().ok().map(|state| state.workbook))
            .collect::<Option<_>>()?;
        let free = |id: &u64| {
            state.runtime.session_of(*id).is_some_and(|session| session.try_borrow_mut().is_ok())
        };
        Some(state.open_workbooks().into_iter().filter(|id| !shown.contains(id)).filter(free).collect())
    }

    /// The next window, on open workbook `id`, with what the program gave this one: its functions, add-ins, clock and
    /// macro security. The workbook's own macros start as its file and the person's choices say, once the window's page
    /// is there ([`SkinHost::start_with_page`]).
    pub fn beside(&self, id: u64) -> Option<Self> {
        let state = self.state.try_borrow().ok()?;
        let siblings = state.shelf.siblings()?;
        let new = Self::attach(state.runtime.clone(), id, state.read_only, state.host_profile.clone())?;
        let project = state.runtime.project_of(id).and_then(|project| project.downcast().ok());
        siblings.join(&new.state);
        {
            let mut next = new.state.borrow_mut();
            next.session_mut().set_calculation_budget(calc_host::WorkBudget::evaluations(64));
            next.external_functions = state.external_functions.clone();
            next.rtd_connector = state.rtd_connector.clone();
            next.addins = state.addins.clone();
            next.wall_clock = state.wall_clock;
            next.function_info_reader = state.function_info_reader;
            next.number_shortcuts = state.number_shortcuts.clone();
            next.macros = state.macros.beside_without_page();
            next.shelf.keep_to_own_window(siblings.clone());
            let opened = siblings.opened.borrow_mut().remove(&id);
            next.take_in(opened, project);
            next.take_in_functions();
            let empty = siblings.empty.borrow().contains(&id);
            if empty {
                siblings.empty.borrow_mut().retain(|other| *other != id);
                next.take_as_starter();
            } else if !next.shelf.has_opened() {
                // A macro opened or made it, and may have changed it.
                let copy = next.copy_as_it_is();
                next.shelf.keep_opened(copy);
                if !next.session().is_saved() {
                    // No file has what the macro did.
                    next.journaled = Revision(u64::MAX);
                }
            }
            next.update_selection(SelectionCause::Open);
        }
        Some(new)
    }

    /// The name and content of the workbook as this window got it, once: what a person's later changes are made to.
    pub fn take_opened(&self) -> Option<(String, Vec<u8>)> {
        self.state.borrow_mut().shelf.take_opened()
    }

    /// The workbook's revision, when it has unsaved changes that the page's recovery journal cannot bring back: those of
    /// macros, add-ins and COM clients.
    pub fn unjournaled(&self) -> Option<Revision> {
        let unsaved = self.file()?.unsaved;
        let state = self.state.try_borrow().ok()?;
        let now = state.stamp().model;
        (unsaved && now != state.journaled).then_some(now)
    }

    /// A copy of the workbook as it is, from which the page's journal goes on: its name, its stamp and its content. `None`
    /// for a workbook that DNA Calc cannot write.
    pub fn copy_for_recovery(&self) -> Option<(String, Stamp, Vec<u8>)> {
        let mut state = self.state.try_borrow_mut().ok()?;
        let (name, bytes) = state.copy_as_it_is()?;
        let at = state.stamp();
        state.journaled = at.model;
        Some((name, at, bytes))
    }

    /// The workbook came back from a copy with changes that no file has.
    pub fn recovered_unsaved(&self) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.session_mut().set_saved(false);
            state.save_revision += 1;
        }
    }

    /// Makes an empty workbook, which waits for a window of its own. The first file opened there takes its place. Fails
    /// before the program's first page has come, and while the workbook is busy.
    pub fn make_empty_beside(&self) -> Result<u64, Refusal> {
        let name = {
            let mut state = self.state.try_borrow_mut().map_err(|_| crate::invalid("The workbook is busy."))?;
            state.next_book_name()
        };
        let state = self.state.borrow();
        let windows = state.shelf.siblings().ok_or_else(|| crate::invalid("The window is not ready."))?;
        let source = std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package()));
        let options = state.session().host().options().regional();
        let session = calc_host::HostSession::open_named(source, &calc_host::OpenPolicy::default(), options, &name)
            .map_err(|why| Refusal::Excel { reason: format!("{why:?}") })?;
        let session = Rc::new(RefCell::new(session));
        let id = state.runtime.adopt(session.clone());
        // Macros and add-ins reach it, and can close it, as any other.
        state.scope_of_opened(id, &session);
        windows.empty.borrow_mut().push(id);
        Ok(id)
    }

    /// Closes the workbook of this window without saving it; the window itself is the program's to close. The workbook that
    /// was active before becomes the active one. The program has asked about the changes. Fails while a macro runs.
    pub fn close_with_window(&self) -> Result<(), Refusal> {
        let state = self.state.try_borrow().map_err(|_| crate::invalid("The workbook is busy."))?;
        state.no_macro_waits()?;
        let (closes, open) = (state.workbook, state.open_workbooks());
        if state.runtime.active_workbook() == Some(closes) {
            let next = state.runtime.workbook_before(closes, |id| open.contains(&id))
                .or_else(|| open.iter().copied().rev().find(|id| *id != closes));
            if let Some(next) = next {
                state.runtime.switch_workbook(next);
            }
        }
        state.runtime.detach_workbook(closes);
        Ok(())
    }

    /// The workbooks that are open or their names changed: this window lists them again.
    pub fn windows_changed(&self) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.save_revision += 1;
        }
    }

    /// The person chose another default macro security in one of the other windows.
    pub fn take_default_policy(&self, default: MacroPolicy) {
        let mut state = self.state.borrow_mut();
        if state.macros.policy().for_any_file() == default.for_any_file() {
            return;
        }
        let before = state.macros.mode();
        let own = state.macros.policy().under(default);
        state.macros.set_policy(own);
        state.hold_what_is_saved();
        state.follow_level(before);
    }
}

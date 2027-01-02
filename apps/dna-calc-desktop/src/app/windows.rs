//! Each open workbook in a window of its own (dc-o1yy3), as in Excel. Whoever opens or makes a workbook, a person, a macro
//! or an add-in, leaves it in the program's runtime; once per tick, when nothing holds a workbook, the program makes the
//! windows that are missing, takes away those whose workbook has closed, and keeps the active window and the runtime's
//! active workbook the same.
//!
//! A program that serves COM clients keeps its one window, which shows the active workbook.
use super::App;
use super::closing::CloseAnswer;
use super::window::Window;
use crate::journal::Number;
use calc_host::automation::HostRuntime;
use calc_platform_desktop::folders::page_data;
use calc_platform_desktop::{Shell, client_size, enable_window, show_window, window_active, window_visible};
use calc_skin_host::{OwnWindows, SkinHost, WireSession};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    time::{Duration, Instant},
};

/// What the program keeps of its windows together.
pub(super) struct Windows {
    pub(super) desk: Rc<OwnWindows>,
    /// The window that had the keyboard at the last look, by its number; 0 for none of them.
    focus: Cell<usize>,
    /// The windows that are to go, once nothing answers for them.
    leaving: RefCell<Vec<Rc<Window>>>,
    /// The workbooks no window could be made for. The person has been told.
    refused: RefCell<BTreeSet<u64>>,
    /// The names of the open workbooks that the windows were last told.
    names: RefCell<Vec<(u64, String, bool)>>,
    looked: Cell<Instant>,
    /// The program is closing one window after the other, and whether it asks about changes.
    quitting: Cell<Option<bool>>,
    lost: RefCell<Vec<u32>>,
}

/// How often the windows' titles and lists are compared with the workbooks.
const LOOK: Duration = Duration::from_millis(200);

/// How long a workbook has to stay as macros left it before a copy is made for recovery.
const REST: Duration = Duration::from_secs(2);
const BETWEEN_COPIES: Duration = Duration::from_secs(20);

/// A page that ends this soon after it came back would do so again and again: the person hears of it in between.
#[cfg(target_os = "macos")]
const SOON: Duration = Duration::from_secs(30);

impl Windows {
    pub(super) fn new(debugging: bool) -> Self {
        Self {
            desk: Rc::default(),
            focus: Cell::new(0),
            leaving: RefCell::default(),
            refused: RefCell::default(),
            names: RefCell::default(),
            looked: Cell::new(Instant::now()),
            quitting: Cell::new(None),
            lost: RefCell::new(if debugging { Vec::new() } else { crate::journal::lost_windows(&page_data()) }),
        }
    }
}

/// While this is held a dialog is open, and only its own window answers.
pub(super) struct Asking(Vec<Rc<Window>>);

impl Drop for Asking {
    fn drop(&mut self) {
        for window in &self.0 {
            enable_window(window.shell.hwnd(), true);
        }
    }
}

impl App {
    /// The other windows wait while a dialog of the program is open.
    pub(super) fn asking(&self) -> Asking {
        let shown = self.window();
        // One that waits already is another dialog's to wake.
        let others = self.open_windows().into_iter().filter(|window| !Rc::ptr_eq(window, &shown) && enable_window(window.shell.hwnd(), false));
        Asking(others.collect())
    }

    /// Once per tick.
    pub(super) fn tend_windows(self: &Rc<Self>) {
        let answering = !self.serving.borrow().is_empty() || super::HOLDING.get() || self.in_vba_break();
        #[cfg(target_os = "macos")]
        if !answering {
            self.bring_pages_back();
        }
        if answering || self.with_shown_host(|host| host.busy()).unwrap_or(true) {
            return;
        }
        self.keep_copies();
        let Some(windows) = &self.own_windows else { return };
        for window in windows.leaving.take() {
            self.take_away(&window);
        }
        self.follow_focus(windows);
        self.make_missing_windows(windows);
        let runtime = HostRuntime::thread_default();
        for window in self.open_windows() {
            // A macro or an add-in closed its workbook.
            if window.workbook.get().is_none_or(|id| runtime.session_of(id).is_some()) {
                continue;
            }
            // Nobody can work in the last window without one: an empty workbook takes its place, in a window of its own. Where
            // no window can be made, this one stays, with what it shows.
            if self.open_windows().len() == 1 && windows.refused.borrow().is_empty() {
                let _for = self.serving(&window);
                if let Some(Ok(_)) = self.with_shown_host(|host| host.make_empty_beside()) {
                    self.make_missing_windows(windows);
                }
            }
            if self.open_windows().len() > 1 {
                self.record_close(&window);
                self.take_away(&window);
            }
        }
        self.follow_active_workbook();
        self.name_windows(windows);
        self.go_on_quitting(windows);
    }

    /// What macros, add-ins and COM clients changed is in no page's journal. Once they rest for a moment, the page gets a
    /// copy of the workbook to go on from.
    fn keep_copies(&self) {
        for window in self.open_windows() {
            let connected = window.skin.try_borrow().is_ok_and(|skin| skin.has_primary());
            if window.web.is_none() || !connected || window.opened.borrow().is_some() {
                continue;
            }
            let _for = self.serving(&window);
            let now = Instant::now();
            let changed = self.with_shown_host(|host| host.unjournaled()).flatten();
            let since = match (changed, window.unjournaled.get()) {
                (None, _) => {
                    window.unjournaled.set(None);
                    continue;
                }
                (Some(change), Some((seen, since))) if change == seen => since,
                (Some(change), _) => {
                    window.unjournaled.set(Some((change, now)));
                    continue;
                }
            };
            if now.duration_since(since) < REST || now < window.next_copy.get() {
                continue;
            }
            if let Some((name, at, bytes)) = self.with_shown_host(|host| host.copy_for_recovery()).flatten() {
                self.post(&format!("desktop:kept:{}", serde_json::json!([name, at])), Some(&bytes));
            }
            // A large workbook takes the program's time at most now and then.
            window.next_copy.set(Instant::now() + BETWEEN_COPIES.max(now.elapsed() * 50));
        }
    }

    /// A window whose page ended is blank. It gets the page again, with its workbook as it is: that is the program's, and
    /// nothing of it was lost.
    #[cfg(target_os = "macos")]
    fn bring_pages_back(&self) {
        for window in self.open_windows() {
            if !window.page_ended.get() {
                continue;
            }
            let _for = self.serving(&window);
            // Before a page had connected there may be no workbook yet, and none to wait for.
            if self.with_shown_host(|host| host.busy()).unwrap_or(false) {
                continue;
            }
            let Ok(mut carrier) = window.skin.try_borrow_mut() else { continue };
            window.page_ended.set(false);
            eprintln!("dna-calc-desktop: the page's process ended; the page loads again");
            if let Some(wire) = carrier.leave_page() {
                window.given.replace(Some(wire));
                window.journal_anew.set(true);
            }
            drop(carrier);
            let soon = window.page_again.replace(Some(Instant::now())).is_some_and(|last| last.elapsed() < SOON);
            if soon {
                self.tell("DNA Calc's page stopped working again. Your workbook is still open: choose OK to show it once more, and then save it.");
            }
            if let Err(why) = window.load_again(&self.options, window.journal_anew.get()) {
                eprintln!("dna-calc-desktop: the page does not load again: {why}");
            }
        }
    }

    /// The journal of a page that took the place of one that ended begins with the workbook as it is now.
    pub(super) fn begin_journal_anew(&self) {
        let unsaved = self.shown_file().is_some_and(|file| file.unsaved);
        let Some((name, at, bytes)) = self.with_shown_host(|host| host.copy_for_recovery()).flatten() else { return };
        let what = if unsaved { format!("kept:{}", serde_json::json!([name, at])) } else { format!("opened:{name}") };
        self.post(&format!("desktop:{what}"), Some(&bytes));
    }

    /// The person went to another window: its workbook is the active one.
    fn follow_focus(&self, windows: &Windows) {
        let focused = self.open_windows().into_iter().find(|window| window_active(window.shell.hwnd()));
        let number = focused.as_ref().map_or(0, |window| window.shell.hwnd());
        if windows.focus.replace(number) == number {
            return;
        }
        if let Some(window) = focused
            && !Rc::ptr_eq(&window, &self.active.borrow())
            && let Some(id) = window.workbook.get()
        {
            HostRuntime::thread_default().switch_workbook(id);
            self.make_active(&window);
        }
    }

    /// A macro, an add-in or View, Switch Windows activated another workbook: its window comes forward.
    fn follow_active_workbook(&self) {
        let Some(active) = HostRuntime::thread_default().active_workbook() else { return };
        let window = self.open_windows().into_iter().find(|window| window.workbook.get() == Some(active));
        if let Some(window) = window
            && !Rc::ptr_eq(&window, &self.active.borrow())
        {
            self.make_active(&window);
            if self.shows() {
                show_window(window.shell.hwnd(), true);
            }
        }
    }

    fn make_active(&self, window: &Rc<Window>) {
        *self.active.borrow_mut() = window.clone();
        #[cfg(windows)]
        crate::automation::ACTIVE_WINDOW.store(window.shell.hwnd(), std::sync::atomic::Ordering::SeqCst);
        self.switch_classic_automation();
    }

    /// Whether the program's windows show: a hidden one gets no window that shows.
    fn shows(&self) -> bool {
        self.open_windows().iter().any(|window| window_visible(window.shell.hwnd()))
    }

    fn make_missing_windows(self: &Rc<Self>, windows: &Windows) {
        // The windows that a lost program had, each of which finds its journal by its number.
        loop {
            let lost = windows.lost.borrow().first().copied();
            let Some(lost) = lost else { break };
            let Some(number) = Number::again(&page_data(), lost) else {
                windows.lost.borrow_mut().remove(0);
                continue;
            };
            let Some(Ok(id)) = self.with_shown_host(|host| host.make_empty_beside()) else { return };
            windows.lost.borrow_mut().remove(0);
            self.make_window(windows, id, Some(number));
        }
        let missing = self.with_shown_host(|host| host.without_window()).flatten().unwrap_or_default();
        for id in missing {
            if !windows.refused.borrow().contains(&id) {
                self.make_window(windows, id, None);
            }
        }
    }

    fn make_window(self: &Rc<Self>, windows: &Windows, id: u64, number: Option<Number>) {
        if let Err(why) = self.try_make_window(id, number) {
            windows.refused.borrow_mut().insert(id);
            self.tell(&format!("DNA Calc could not open another window: {why}"));
        }
    }

    fn try_make_window(self: &Rc<Self>, id: u64, number: Option<Number>) -> Result<(), String> {
        let host = self.with_shown_host(|host| host.beside(id)).flatten().ok_or("the workbook is in use")?;
        let session = HostRuntime::thread_default().session_of(id).ok_or("the workbook has closed")?;
        if let Ok(mut session) = session.try_borrow_mut() {
            session.set_fetch_route(self.fetch.clone());
            session.set_import_route(Rc::new(super::LocalFiles));
        }
        let taken: Vec<_> = self.open_windows().iter().filter_map(|window| window.journal.as_ref())
            .map(|journal| journal.window()).collect();
        let number = number.unwrap_or_else(|| Number::free(&page_data(), &taken, self.options.debugging));
        let shell = Rc::new(Shell::new(super::files::TITLE)?);
        let (width, height) = client_size(self.window().frame).unwrap_or(self.options.size);
        #[cfg(any(target_os = "macos", windows))]
        super::window::prepare(&shell)?;
        let browser = Window::begin(&shell, &self.options);
        let window = Rc::new(Window::new(shell, browser, &self.options, number)?);
        window.workbook.set(Some(id));
        window.opened.replace(host.take_opened());
        window.given.replace(Some(WireSession::from_host(host)));
        self.connect(&window)?;
        window.load(&self.options)?;
        let last = self.open_windows().last().map_or(self.window().shell.hwnd(), |last| last.shell.hwnd());
        window.shell.step_from(last);
        match self.shows() {
            true => window.shell.show(width, height),
            false => window.shell.size(width, height),
        }
        self.windows.borrow_mut().push(window);
        Ok(())
    }

    /// The window goes, its workbook having closed.
    fn take_away(&self, window: &Rc<Window>) {
        self.windows.borrow_mut().retain(|open| !Rc::ptr_eq(open, window));
        self.break_held.borrow_mut().retain(|(of, _)| !Rc::ptr_eq(of, window));
        // The form in it can't be answered any more: the others don't wait for it.
        let homes = self.form_homes.borrow();
        self.modal_forms.borrow_mut().retain(|form, _| !homes.get(form).and_then(|home| home.upgrade()).is_some_and(|home| Rc::ptr_eq(&home, window)));
        drop(homes);
        window.shell.set_close_handler(None);
        // The add-ins know the program by its first window, which therefore stays, out of sight.
        show_window(window.shell.hwnd(), false);
        window.given.take();
        drop(window.skin.replace(crate::carrier::SkinCarrier::new()));
        if !Rc::ptr_eq(window, &self.active.borrow()) {
            return;
        }
        let active = HostRuntime::thread_default().active_workbook();
        let open = self.open_windows();
        let next = open.iter().find(|open| open.workbook.get() == active).or(open.last());
        if let Some(next) = next {
            self.make_active(next);
            show_window(next.shell.hwnd(), true);
        }
    }

    /// Closing `window` may go ahead: its workbook closes, and the answer is whether the program ends with it.
    pub(super) fn leave(&self, window: &Rc<Window>) -> CloseAnswer {
        let Some(windows) = &self.own_windows else { return CloseAnswer::Ends };
        if self.open_windows().len() == 1 {
            return CloseAnswer::Ends;
        }
        match self.with_shown_host(|host| host.close_with_window()) {
            Some(Ok(())) => {
                windows.leaving.borrow_mut().push(window.clone());
                CloseAnswer::Closes
            }
            _ => {
                self.tell(&super::files::busy());
                CloseAnswer::Stays
            }
        }
    }

    /// `Application.Quit` of a macro or an add-in: every window closes, with the questions that go with it.
    pub(super) fn quit_all(&self, ask: bool) -> bool {
        let Some(windows) = &self.own_windows else { return self.request_close(ask) };
        windows.quitting.set(Some(ask));
        false
    }

    /// Whether the program is closing its windows, one after the other.
    pub(super) fn is_quitting(&self) -> bool {
        self.own_windows.as_ref().is_some_and(|windows| windows.quitting.get().is_some())
    }

    /// The person kept a workbook open: the program does not end.
    pub(super) fn stops_quitting(&self) {
        if let Some(windows) = &self.own_windows {
            windows.quitting.set(None);
        }
    }

    fn go_on_quitting(&self, windows: &Windows) {
        let Some(ask) = windows.quitting.get() else { return };
        let window = self.active.borrow().clone();
        let asked = window.skin.try_borrow().map_or(true, |carrier| carrier.is_closing());
        if asked || !windows.leaving.borrow().is_empty() {
            return;
        }
        let _for = self.serving(&window);
        if self.request_close(ask) && self.leave(&window) == CloseAnswer::Ends {
            self.quit.set(true);
        }
    }

    /// The titles, the lists of open workbooks and the default macro security follow what happened in any window.
    fn name_windows(&self, windows: &Windows) {
        if windows.looked.get().elapsed() < LOOK {
            return;
        }
        windows.looked.set(Instant::now());
        let mut names = Vec::new();
        for window in self.open_windows() {
            let _for = self.serving(&window);
            let Some(file) = self.shown_file() else { return };
            // A Mac names the program beside the window's title itself, in the menu bar and the Dock.
            let title = if cfg!(target_os = "macos") { file.title.clone() } else { format!("{} - {}", file.title, super::files::TITLE) };
            if *window.title.borrow() != title {
                window.shell.set_title(&title);
                window.title.replace(title);
            }
            #[cfg(target_os = "macos")]
            window.shell.set_file(file.location.as_deref(), file.unsaved);
            if file.unsaved
                && let Some(Err(why)) = window.journal.as_ref().map(|journal| journal.has_changes())
            {
                eprintln!("dna-calc-desktop: this window will not come back after a failure: {why}");
            }
            names.push((window.workbook.get().unwrap_or_default(), file.title, file.unsaved));
            self.with_shown_host(|host| host.take_default_policy(self.macro_policy.get()));
        }
        if *windows.names.borrow() != names {
            for window in self.open_windows() {
                let _for = self.serving(&window);
                self.with_shown_host(SkinHost::windows_changed);
            }
            windows.names.replace(names);
        }
    }
}

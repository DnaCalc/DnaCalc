//! The program without COM, which only Windows has: it stands in for `com.rs` and `classic_com.rs`. Rebuilt native
//! add-ins reach the workbook through the C API alone here.
use super::App;
use calc_addin_host::AddinHost;
use calc_host::automation::HostRuntime;
use crate::addins::ComAdmission;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) struct Com {
    /// The workbook the program held before Classic's page connected.
    provisional: Cell<Option<u64>>,
    /// Lets the add-ins' waiting macros change the workbook.
    macros: calc_skin_host::AddinMacros,
    /// The workbook and the sheet names that the add-ins were told of.
    sheets: RefCell<Option<(calc_skin::WorkbookId, Vec<String>)>>,
}

impl Com {
    pub(super) fn bind(
        _: &AddinHost,
        _: &Rc<RefCell<calc_host::HostSession>>,
        _: &Rc<HostRuntime>,
        book: u64,
        _: bool,
        _: usize,
    ) -> Result<Self, String> {
        crate::page_files::install();
        Ok(Self { provisional: Cell::new(Some(book)), macros: Default::default(), sheets: RefCell::default() })
    }

    pub(super) fn page_connects(&self) {}

    pub(super) fn waits_for_page(&self) -> bool {
        false
    }

    pub(super) fn workbook_renamed(&self) {
        self.sheets.replace(None);
    }
}

pub(super) fn started(_by_person: bool, _page: bool) {}

pub(super) fn quit_asked() -> bool {
    false
}

pub(super) fn admit(_: &AddinHost, _: &ComAdmission) -> Result<(), String> {
    Ok(())
}

pub(super) fn refuse_calls(_: crate::vba_debug::Stopped, _: &mut bool) {}

impl App {
    /// Classic's workbook has opened: the one the program held until then goes.
    pub(super) fn bind_classic_automation(&self) {
        drop(self.provisional.replace(None));
        if let Some(book) = self.com.provisional.take() {
            HostRuntime::thread_default().release_session(book);
        }
    }

    /// Another of the open workbooks came on show.
    pub(super) fn switch_classic_automation(&self) {
        self.sync_classic_automation();
    }

    /// Tell the add-ins' C API the sheets of the workbook on show, when they have changed.
    pub(super) fn sync_classic_automation(&self) {
        let Some(session) = self.classic_workbook.get().and_then(|book| HostRuntime::thread_default().session_of(book))
        else {
            return;
        };
        let (Ok(session), Ok(addins)) = (session.try_borrow(), self.addins.try_borrow()) else { return };
        let names = session.host().sheets().iter().map(|sheet| sheet.name().text().to_string_lossy().to_string());
        let seen = (session.host().skin_stamp().workbook, names.collect::<Vec<_>>());
        if self.com.sheets.borrow().as_ref() == Some(&seen) {
            return;
        }
        let full = session.file_full_name();
        let book = full.rsplit(['/', '\\']).next().unwrap_or(full);
        let active = session.selection().active.map(|at| at.sheet());
        for (sheet, name) in session.host().sheets().iter().zip(&seen.1) {
            addins.native().set_sheet(sheet.id(), format!("[{book}]{name}"), Some(sheet.id()) == active);
        }
        self.com.sheets.replace(Some(seen));
    }

    pub(super) fn bind_sheets(&self) {}

    pub(super) fn publish_workbook(&self) {}

    pub(super) fn publish_automation(&self) -> Result<(), String> {
        Err("this program needs its page: it serves no COM clients".into())
    }

    pub(super) fn start_com_addins_when_workbook_ready(&self) {}

    pub(super) fn update_ribbon(&self, _: Option<u64>) {}

    pub(super) fn admit_com_addins(&self) {}

    /// Once per tick, with no workbook held: the macros that native add-ins queued, which Excel runs when it is idle.
    /// Until the page has its workbook they wait: the provisional one is never seen.
    pub(super) fn run_addin_macros(&self) {
        let Ok(addins) = self.addins.try_borrow() else { return };
        if self.skin.try_borrow().map_or(true, |carrier| carrier.primary().is_none()) {
            return;
        }
        let calculating = || self.with_shown_host(|host| host.has_pending_calculation()).unwrap_or(true);
        if !addins.native().has_queued_macros() || calculating() {
            return;
        }
        self.sync_classic_automation();
        let changed = self.with_shown_host(|host| crate::addins::run_queued(&addins, &self.com.macros, host));
        drop(addins);
        if changed == Some(true) && let Err(why) = self.addin_list.registered_again(self) {
            eprintln!("dna-calc-desktop: {why}");
        }
        self.post_primary_packets();
    }

    /// Once per tick: the add-ins' commands that wait to hear of an event in the workbook join what is asked.
    pub(super) fn tell_addins(&self) {
        self.with_shown_host(|host| self.com.macros.tell_events(host, &self.addin_list.desk));
    }

    /// An event such as `WorkbookBeforeSave` waits for the commands of the add-ins that listen to it.
    pub(super) fn let_events_ask_addins(self: &std::rc::Rc<Self>) {
        let app = std::rc::Rc::downgrade(self);
        self.com.macros.runs_at_once(std::rc::Rc::new(move |_, command, workbook| {
            let app = app.upgrade().ok_or("DNA Calc is closing.")?;
            crate::addins::run_now(&app.addins, command, workbook)
        }));
        let app = std::rc::Rc::downgrade(self);
        self.com.macros.shows_messages(std::rc::Rc::new(move |text, title, buttons| {
            let app = app.upgrade()?;
            let (held, asked) = (super::HOLDING.replace(true), super::ASKING.replace(true));
            let answer = message_box(app.frame, text, title, buttons);
            super::HOLDING.set(held);
            super::ASKING.set(asked);
            answer
        }));
    }

    pub(super) fn run_addin_command(
        &self,
        addin: &str,
        command: &str,
        workbook: calc_skin::WorkbookId,
    ) -> Result<(), String> {
        self.sync_classic_automation();
        let ran = self
            .with_shown_host(|host| {
                crate::addins::run_on(&self.addins, &self.com.macros, host, addin, command, workbook)
            })
            .unwrap_or_else(|| Err(super::files::busy()));
        self.post_primary_packets();
        ran
    }

    pub(super) fn unload_addin(&self, path: &std::path::Path) -> Result<(), String> {
        self.sync_classic_automation();
        let ended = self.with_shown_host(|host| crate::addins::unload_on(&self.addins, &self.com.macros, host, path));
        self.post_primary_packets();
        // No window can show what it does, so it closes without a workbook.
        ended.unwrap_or_else(|| self.addins.try_borrow_mut().map_err(|_| super::files::busy())?.unload(path))
    }

    /// The program ends.
    pub(super) fn close_com_addins(&self) {
        let list = self.addin_list.desk.list();
        self.with_shown_host(|host| crate::addins::close_com_addins(&self.addins, &self.com.macros, host, &list));
    }

    pub(super) fn forget_addin(&self, addin: &str) {
        self.com.macros.forget(addin);
    }

    pub(super) fn connect_com_addin(&self, _: &str, _: bool) -> Result<(), String> {
        Err("Registered COM add-ins need Windows.".into())
    }

    /// Only a program that a COM client started ends with its clients.
    pub(super) fn nobody_left(&self) -> bool {
        false
    }
}

/// A message box with the buttons that `MsgBox` has for `buttons`, and its answer.
fn message_box(frame: *mut std::ffi::c_void, text: &str, title: &str, buttons: i32) -> Option<i32> {
    use calc_platform_desktop::dialogs::{self, Buttons, Pressed};
    let (choices, ok) = match buttons & 7 {
        0 => (Buttons::Ok, 1),
        1 => (Buttons::OkCancel, 1),
        3 => (Buttons::YesNoCancel, 1),
        4 => (Buttons::YesNo, 1),
        // Retry and Cancel. The box says OK for Retry.
        5 => (Buttons::OkCancel, 4),
        _ => return None,
    };
    let stop = buttons & 0x70 == 0x10;
    Some(match dialogs::message(frame, title, text, choices, stop) {
        Pressed::Ok => ok,
        Pressed::Cancel => 2,
        Pressed::Yes => 6,
        Pressed::No => 7,
    })
}

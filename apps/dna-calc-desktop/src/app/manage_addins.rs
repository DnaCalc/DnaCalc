//! The program's side of the Add-ins window (dc-flud4): its file dialog, the workbook the functions go to, and the
//! registered COM add-ins of the object model.
use super::App;
use crate::addins::AddinProgram;
use calc_addin_host::AddinHost;
use calc_host::CallableTable;
use calc_platform_desktop::dialogs::{self, FileFilter};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

pub(super) const BUSY: &str = "DNA Calc is busy with another add-in. Try again.";

impl App {
    /// Once per tick, with no workbook held: the add-in the person asked for last, and what the list says of the
    /// COM add-ins; where there are none, the macros that native add-ins queued.
    pub(super) fn serve_addins(&self) {
        let waits = calc_host::automation::HostRuntime::thread_default().macro_waits();
        // A message loop inside a macro, a dialog or an add-in ticks too, and then the workbook is held.
        let held = self.window().skin.try_borrow_mut().is_err() || self.with_shown_host(|host| host.busy()).unwrap_or(true);
        if waits || held || super::HOLDING.get() || self.in_vba_break() {
            return;
        }
        #[cfg(not(windows))]
        self.tell_addins();
        self.addin_list.serve(self);
        #[cfg(windows)]
        self.list_com_addins();
        #[cfg(not(windows))]
        self.run_addin_macros();
    }
}

#[cfg(target_os = "linux")]
const PATTERNS: &str = "*.xll;*.so;*.dll;*.xlam;*.xla;*.zip;manifest*.xml;manifest*.json";
#[cfg(not(target_os = "linux"))]
const PATTERNS: &str = "*.xll;*.so;*.xlam;*.xla;*.zip;manifest*.xml;manifest*.json";

impl AddinProgram for App {
    fn native(&self) -> &RefCell<AddinHost> {
        &self.addins
    }

    fn choose_file(&self) -> Result<Option<PathBuf>, String> {
        let _others = self.asking();
        dialogs::open_file(
            self.window().frame,
            "Browse",
            &[
                FileFilter { name: "Add-ins", patterns: PATTERNS },
                FileFilter { name: "All files", patterns: "*.*" },
            ],
        )
    }

    fn publish(&self, functions: CallableTable) -> Result<(), String> {
        for window in self.open_windows() {
            let _for = self.serving(&window);
            self.with_shown_host(|host| host.set_external_functions(functions.clone())).ok_or_else(super::files::busy)??;
        }
        *self.functions.borrow_mut() = Some(functions);
        Ok(())
    }

    fn with_workbook(&self, with: &mut dyn FnMut(&mut calc_host::HostSession)) {
        for window in self.open_windows() {
            let _for = self.serving(&window);
            self.with_shown_host(|host| host.with_session(calc_skin::SelectionCause::Open, &mut *with));
        }
    }

    fn with_page(&self, with: &mut dyn FnMut(&calc_skin_host::SkinHost)) {
        let shown = self.window();
        let others = self.open_windows().into_iter().filter(|window| !Rc::ptr_eq(window, &shown));
        // The one the person works in has the last word.
        for window in others.chain([shown.clone()]) {
            let _for = self.serving(&window);
            self.with_shown_host(|page| with(page));
        }
    }

    fn macro_policy(&self) -> calc_macro_security::MacroPolicy {
        self.macro_policy.get()
    }

    fn connect_com(&self, progid: &str, connect: bool) -> Result<(), String> {
        self.connect_com_addin(progid, connect)
    }

    fn run_command(&self, addin: &str, command: &str, workbook: calc_skin::WorkbookId) -> Result<(), String> {
        self.run_addin_command(addin, command, workbook)
    }

    #[cfg(not(windows))]
    fn unload(&self, path: &std::path::Path) -> Result<(), String> {
        self.unload_addin(path)
    }

    fn forget(&self, addin: &str) {
        self.forget_addin(addin);
    }
}

//! The program's side of the Add-ins window (dc-flud4): its file dialog, the workbook the functions go to, and the
//! registered COM add-ins of the object model.
use super::App;
use crate::addins::AddinProgram;
use calc_addin_host::AddinHost;
use calc_host::{CallableTable, automation::HostRuntime};
use calc_platform_desktop::dialogs::{self, FileFilter};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

pub(super) const BUSY: &str = "DNA Calc is busy with another add-in. Try again.";

impl App {
    /// Once per tick, with no workbook held: the add-in the person asked for last, and what the list says of the
    /// COM add-ins; where there are none, the macros that native add-ins queued.
    pub(super) fn serve_addins(&self) {
        if self.holds_workbook() {
            return;
        }
        #[cfg(not(windows))]
        self.tell_addins();
        self.addin_list.serve(self);
        #[cfg(windows)]
        {
            self.list_com_addins();
            self.addin_list.desk.tell_missing(None, HostRuntime::thread_default().take_missing_commands());
        }
        #[cfg(not(windows))]
        self.run_addin_macros();
        self.run_due_macro();
    }

    /// `Application.RegisterXLL` of a macro, an add-in or another program.
    #[cfg(windows)]
    pub(super) fn register_xll(&self, path: &str) -> Result<bool, String> {
        let path = PathBuf::from(path);
        let loaded = self.addin_list.register_xll(&path, self)?;
        if !loaded && path.exists() {
            // The page says so, and that the Add-ins window says why.
            self.not_loaded.borrow_mut().push(path);
        }
        Ok(loaded)
    }

    /// Run one macro whose time has come (`OnTime`) or whose sheet calculated (`OnCalculate`).
    fn run_due_macro(&self) {
        let ready = !self.with_shown_host(|host| host.has_pending_calculation()).unwrap_or(true);
        let Some(outcome) = HostRuntime::thread_default().run_due_scheduled_macro(ready) else { return };
        self.with_shown_host(|host| {
            host.show_waiting_prompt();
            if let Err(why) = outcome {
                host.with_session(calc_skin::SelectionCause::Macro { procedure: "Application.OnTime".into() }, |session| {
                    session.record_scheduled_macro_failure(why.description());
                });
            }
        });
        self.post_primary_packets();
    }
}

/// The XLLs' commands, for a key, a time or a calculation. The object model gives them the workbook, so they run at once.
#[cfg(windows)]
pub(super) struct Commands(pub(super) std::rc::Weak<App>);

#[cfg(windows)]
impl calc_host::automation::AddinCommands for Commands {
    fn knows(&self, name: &str) -> bool {
        let Some(app) = self.0.upgrade() else { return false };
        let Ok(addins) = app.addins.try_borrow() else { return false };
        addins.xll_commands().iter().any(|(_, commands)| commands.iter().any(|known| known.eq_ignore_ascii_case(name)))
    }

    fn run(&self, name: &str) -> Result<(), String> {
        self.0.upgrade().ok_or("DNA Calc is closing.")?.run_xll_command(name)
    }
}

#[cfg(windows)]
impl App {
    pub(super) fn run_xll_command(&self, name: &str) -> Result<(), String> {
        let addins = self.addins.try_borrow().map_err(|_| BUSY)?;
        // Its C API reaches the workbook, and the others that it goes to, as on the other systems. COM can call in
        // meanwhile, so the workbook is not held.
        let model = self.com.automation.borrow().clone();
        let workbook = calc_host::c_api_macros::AddinWorkbook::new(model, self.com.objects.clone(), None);
        let before = addins.native().set_macro_workbook(Some(Rc::new(workbook)));
        let ran = addins.run(name, &[]);
        addins.native().set_macro_workbook(before);
        ran.map(drop)
    }
}

#[cfg(target_os = "linux")]
const PATTERNS: &str = "*.xll;*.so;*.dll;*.xlam;*.xla;*.zip;manifest*.xml;manifest*.json";
#[cfg(windows)]
const PATTERNS: &str = "*.xll;*.xlam;*.xla;*.zip;manifest*.xml;manifest*.json";
#[cfg(not(any(windows, target_os = "linux")))]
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

    fn press_com(&self, progid: &str, press: &calc_skin_host::RibbonPress) -> Result<(), String> {
        self.press_com_ribbon(progid, press)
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

    fn holds_workbook(&self) -> bool {
        let waits = HostRuntime::thread_default().macro_waits();
        // A message loop inside a macro, a dialog or an add-in ticks too, and then the workbook is held.
        let held = self.window().skin.try_borrow_mut().is_err() || self.with_shown_host(|host| host.busy()).unwrap_or(true);
        let other = || self.open_windows().into_iter().any(|window| {
            let _for = self.serving(&window);
            self.with_shown_host(|host| host.busy()) == Some(true)
        });
        waits || held || super::HOLDING.get() || self.in_vba_break() || other()
    }
}

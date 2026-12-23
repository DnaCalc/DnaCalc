//! The program's side of the Add-ins window (dc-flud4): its file dialog, the workbook the functions go to, and the
//! registered COM add-ins of the object model.
use super::App;
use crate::addins::{AddinProgram, ComEntry};
use calc_addin_host::AddinHost;
use calc_host::CallableTable;
use calc_platform_desktop::dialogs::{self, FileFilter};
use std::cell::RefCell;
use std::path::PathBuf;

const BUSY: &str = "DNA Calc is busy with another add-in. Try again.";

impl App {
    /// Once per tick, with no workbook held: the add-in the person asked for last, and what the list says of the
    /// COM add-ins.
    pub(super) fn serve_addins(&self) {
        let waits = calc_host::automation::HostRuntime::thread_default().macro_waits();
        // A message loop inside a macro, a dialog or an add-in ticks too, and then the workbook is held.
        let held = self.skin.try_borrow_mut().is_err() || self.with_shown_host(|host| host.busy()).unwrap_or(true);
        if waits || held || super::HOLDING.get() || self.in_vba_break() {
            return;
        }
        self.addin_list.serve(self);
        self.list_com_addins();
    }

    fn list_com_addins(&self) {
        if self.start_com_addins.get() {
            return;
        }
        let Ok(projection) = self.addins.try_borrow().map(|addins| addins.projection_handle()) else { return };
        let level = self.macro_policy.get().level();
        let now = Some((level, projection.ribbon_revision()));
        if self.com_listed.get() == now {
            return;
        }
        let allowed = level == calc_macro_security::MacroSecurity::Unguarded;
        // The level can have changed while an add-in was loading, when the object model was not told.
        if let Err(why) = projection.set_registered_com_addins(allowed) {
            eprintln!("dna-calc-desktop: cannot change COM add-in admission: {why}");
        }
        let entries = allowed.then(|| match projection.com_addins() {
            Ok(entries) => entries
                .into_iter()
                .map(|entry| ComEntry {
                    progid: entry.progid,
                    name: entry.name,
                    connected: entry.connected,
                    error: entry.error,
                })
                .collect(),
            Err(why) => {
                eprintln!("dna-calc-desktop: COM add-in list: {why}");
                Vec::new()
            }
        });
        self.addin_list.list_com(entries);
        self.com_listed.set(Some((level, projection.ribbon_revision())));
    }
}

impl AddinProgram for App {
    fn native(&self) -> &RefCell<AddinHost> {
        &self.addins
    }

    fn choose_file(&self) -> Result<Option<PathBuf>, String> {
        dialogs::open_file(
            self.frame,
            "Browse",
            &[
                FileFilter { name: "Add-ins", patterns: "*.xll;*.xlam;*.xla" },
                FileFilter { name: "All files", patterns: "*.*" },
            ],
        )
    }

    fn publish(&self, functions: CallableTable) -> Result<(), String> {
        self.with_shown_host(|host| host.set_external_functions(functions.clone())).ok_or_else(super::files::busy)??;
        *self.functions.borrow_mut() = Some(functions);
        Ok(())
    }

    fn with_workbook(&self, with: &mut dyn FnMut(&mut calc_host::HostSession)) {
        self.with_shown_host(|host| host.with_session(calc_skin::SelectionCause::Open, with));
    }

    fn connect_com(&self, progid: &str, connect: bool) -> Result<(), String> {
        let projection = self.addins.try_borrow().map_err(|_| BUSY)?.projection_handle();
        let done = projection.connect_com_addin(progid, connect);
        self.com_listed.set(None);
        done
    }
}

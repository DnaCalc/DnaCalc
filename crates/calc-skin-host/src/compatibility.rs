//! Windows compatibility for a workbook's macros (dc-hsa5.12): a person's choice for one workbook on this computer, in
//! a program off Windows. The program keeps it, and a file never turns it on.

use crate::{Connection, SkinHost, State, invalid};
use calc_skin::{Refusal, WorkbookId};
use std::rc::Rc;

/// Where the program keeps the choice, by the workbook's full path.
pub trait CompatibilityRecord {
    fn is_on(&self, workbook: Option<&str>) -> bool;
    fn choose(&self, workbook: &str, on: bool) -> Result<(), String>;
}

impl SkinHost {
    /// Offers the choice. Called before [`SkinHost::start_file_macros`].
    pub fn offer_windows_compatibility(&self, record: Rc<dyn CompatibilityRecord>) {
        self.state.borrow_mut().macros.compatibility = Some(record);
    }
}

impl State {
    /// The files of the workbook's macros in a program on this computer, as the person's choice names them.
    pub(crate) fn prepare_own_files(&mut self) {
        let location = self.session().file_location().map(str::to_owned);
        self.macros.windows = self.macros.compatibility.as_ref().is_some_and(|record| record.is_on(location.as_deref()));
        #[cfg(not(target_arch = "wasm32"))]
        if self.macros.desktop() {
            let workbook = location.as_deref().map(std::path::Path::new).filter(|path| path.is_absolute());
            let files = calc_host_vba::macro_files::MacroFiles {
                workbook,
                windows_compatibility: self.macros.windows,
                ..Default::default()
            };
            self.macros.own_files = Some(files.plan().and_then(|plan| plan.open_for_program()));
            if let Some(Ok(files)) = &self.macros.own_files {
                let folder = files.default_directory();
                self.session_mut().set_default_file_path(folder);
            }
            // Macros make and open further workbooks. The files of these are read and written with the rights of the
            // macro that names them; an add-in's own code gets no files here, and an opened file runs no macros.
            calc_host_vba::install_application_in(&self.runtime, calc_host_vba::ApplicationOptions {
                max_steps: calc_host_vba::MACRO_STEPS,
                backend: None,
                loader: None,
                saver: None,
                grant: None,
                context: self.placement().context().clone(),
            });
        }
    }

    /// The workbook has a new place: the choice made for it goes with it.
    pub(crate) fn keep_compatibility(&self) {
        let session = self.session();
        if let (true, Some(record), Some(place)) = (self.macros.windows, &self.macros.compatibility, session.file_location())
            && let Err(why) = record.choose(place, true)
        {
            eprintln!("Windows compatibility is not remembered for {place}: {why}");
        }
    }
}

impl Connection {
    /// The person's choice. Macros that run start again, because the paths they hold would no longer be right.
    pub(crate) fn choose_windows_compatibility(&self, state: &mut State, workbook: WorkbookId, on: bool) -> Result<(), Refusal> {
        self.check_macro_operator(state)?;
        let Some(record) = state.macros.compatibility.clone() else {
            return Err(invalid("Windows compatibility is a choice of the DNA Calc programs for Linux and macOS."));
        };
        if state.stamp().workbook != workbook {
            return Err(Refusal::PolicyRefused);
        }
        if state.macros.windows == on {
            return Ok(());
        }
        let place = state.session().file_location().map(str::to_owned)
            .ok_or_else(|| invalid("Save the workbook first: the choice is kept for its file."))?;
        record.choose(&place, on).map_err(invalid)?;
        state.restart_file_macros().map_err(invalid)
    }
}

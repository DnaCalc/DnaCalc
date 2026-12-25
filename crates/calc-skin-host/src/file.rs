//! The workbook's own file, for a native program that saves it (dc-dac89): what Save writes, where it
//! went, and whether the workbook has changed since.

use crate::SkinHost;
use calc_host::{CalcMode, SaveFailed, SaveFormat, SavePolicy, SkinIntent, SpreadsheetFormat};
use calc_skin::{SelectionCause, WorkbookId};

/// The workbook a window shows, as its Save command sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkbookFile {
    pub workbook: WorkbookId,
    pub name: String,
    /// The full path it was opened from or last saved to.
    pub location: Option<String>,
    pub format: SpreadsheetFormat,
    /// Whether it has changed since it was opened or last saved: its cells, formats, sheets or
    /// names (the model), or its VBA project (an edit in the debugger). A moved selection or scroll
    /// is no change, as in Excel.
    pub unsaved: bool,
}

impl SkinHost {
    /// The identity of the workbook on show: it changes when the view opens another file.
    /// `None` while a request is being served.
    pub fn workbook_id(&self) -> Option<WorkbookId> {
        let state = self.state.try_borrow().ok()?;
        let session = state.session.try_borrow().ok()?;
        Some(session.host().skin_stamp().workbook)
    }

    /// The workbook's file, or `None` while a request is being served.
    pub fn file(&self) -> Option<WorkbookFile> {
        let state = self.state.try_borrow().ok()?;
        let session = state.session.try_borrow().ok()?;
        let stamp = session.host().skin_stamp();
        Some(WorkbookFile {
            workbook: stamp.workbook,
            name: session.host().model().definitions().workbook_name().unwrap_or("Book1").to_owned(),
            location: session.file_location().map(str::to_owned),
            format: state.save_format.unwrap_or_else(|| session.host().loaded().spreadsheet_format()),
            unsaved: stamp.model != state.saved_at.model || !session.is_saved() || state.macros.edited,
        })
    }

    /// Records where the workbook's file is: the native program opened it from there.
    pub fn set_file_location(&self, full_name: String) {
        self.with_session(SelectionCause::Open, |session| {
            session.set_file_location(full_name);
            recalculate(session);
        });
    }

    /// Saves the workbook in `format` as the file `full_name`, whose bytes `write` puts there. The
    /// workbook then has that name and place, and counts as unchanged; when `write` fails it stays as
    /// it was. `Ok(false)` when a BeforeSave handler cancelled the save.
    pub fn save_as(
        &self,
        full_name: &str,
        format: SpreadsheetFormat,
        write: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let name = full_name.rsplit(['/', '\\']).next().unwrap_or(full_name);
        let (runtime, workbook) = {
            let state = self.state.borrow();
            (state.runtime.clone(), state.workbook)
        };
        let saved = self.with_session(SelectionCause::Open, |session| {
            let mut bytes = Vec::new();
            let policy = SavePolicy {
                format: SaveFormat::Spreadsheet(format),
                relocation: session.relocation_to(full_name),
                ..SavePolicy::default()
            };
            let written = match session.save_without_after_event(&policy, &mut bytes) {
                Err(SaveFailed::Cancelled) => return Ok(false),
                Err(error) => Err(error.to_string()),
                Ok(_) => write(&bytes),
            };
            if written.is_ok() && session.host().calculate_before_save() && session.calc_mode() == CalcMode::Manual {
                // The calculation before a save is the application's (Excel, probe P06).
                runtime.calculate_beside(workbook, &SkinIntent::Recalculate, None);
            }
            session.notify_after_save(written.is_ok());
            written?;
            if session.file_location() != Some(full_name) {
                session.set_file_identity(name, format.macro_enabled());
                session.set_file_location(full_name.to_owned());
                recalculate(session);
            }
            session.file_was_written(&bytes);
            session.set_saved(true);
            Ok(true)
        });
        if saved == Ok(true) {
            let mut state = self.state.borrow_mut();
            state.saved_at = state.stamp();
            state.macros.edited = false;
            state.save_format = Some(format);
            state.save_revision += 1;
        }
        saved
    }
}

/// A workbook's name and folder are read by its formulas (`CELL("filename")`); giving it new ones
/// stops the calculation that was running.
fn recalculate(session: &mut calc_host::HostSession) {
    if session.calc_mode() != CalcMode::Manual {
        session.dispatch(SkinIntent::Recalculate);
    }
}

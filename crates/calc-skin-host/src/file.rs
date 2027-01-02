//! The workbook's own file, for a native program that saves it (dc-dac89): what Save writes, where it
//! went, and whether the workbook has changed since.

use crate::SkinHost;
use calc_host::automation::HostRuntime;
use calc_host::{CalcMode, HostSession, SaveFailed, SaveFormat, SavePolicy, SkinIntent, SpreadsheetFormat};
use calc_skin::{SelectionCause, WorkbookId};

/// The workbook a window shows, as its Save command sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkbookFile {
    pub workbook: WorkbookId,
    pub name: String,
    /// The full path it was opened from or last saved to.
    pub location: Option<String>,
    pub format: SpreadsheetFormat,
    /// Whether it has a VBA project, which an .xlsx or .xltx cannot hold.
    pub macros: bool,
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
            macros: session.host().has_vba_project(),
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
    /// it was. `Ok(false)` when a BeforeSave handler cancelled the save. A format that cannot hold the workbook's
    /// macros is refused: see [`Self::save_without_macros`].
    pub fn save_as(
        &self,
        full_name: &str,
        format: impl Into<SaveFormat>,
        write: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        self.save_shown(full_name, format.into(), false, write)
    }

    /// [`Self::save_as`] for a person who agreed that a format without macros leaves them out. The open workbook
    /// keeps them, as in Excel.
    pub fn save_without_macros(
        &self,
        full_name: &str,
        format: impl Into<SaveFormat>,
        write: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        self.save_shown(full_name, format.into(), true, write)
    }

    fn save_shown(
        &self,
        full_name: &str,
        format: SaveFormat,
        drop_macros: bool,
        write: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let (runtime, workbook) = {
            let state = self.state.borrow();
            (state.runtime.clone(), state.workbook)
        };
        let saved = self.with_session(SelectionCause::Open, |session| {
            save_session(&runtime, workbook, session, full_name, (format, drop_macros), write)
        });
        if saved == Ok(true) {
            let mut state = self.state.borrow_mut();
            state.saved_at = state.stamp();
            state.macros.edited = false;
            state.save_format = match format {
                SaveFormat::Spreadsheet(format) => Some(format),
                _ => None,
            };
            state.save_revision += 1;
        }
        saved
    }

    /// The other open workbooks of the application, in opening order: those that macros opened or made and left open,
    /// hidden ones too. Add-ins are none of the person's workbooks, and one that a running macro holds is left out.
    pub fn other_files(&self) -> Vec<(u64, WorkbookFile)> {
        let Ok(state) = self.state.try_borrow() else { return Vec::new() };
        let others = state.open_workbooks().into_iter().filter(|id| *id != state.workbook);
        others.filter_map(|id| {
            let session = state.runtime.session_of(id)?;
            let session = session.try_borrow().ok()?;
            let location = session.file_location().map(str::to_owned);
            let held = state.shelf.of(id);
            let format = held.and_then(|held| held.save_format).or_else(|| location.as_deref().and_then(format_of));
            Some((id, WorkbookFile {
                workbook: session.host().skin_stamp().workbook,
                name: session.host().model().definitions().workbook_name().unwrap_or("Book1").to_owned(),
                format: format.unwrap_or_else(|| session.host().loaded().spreadsheet_format()),
                location,
                macros: session.host().has_vba_project(),
                unsaved: !session.is_saved() || held.is_some_and(|held| held.changed(&session)),
            }))
        }).collect()
    }

    /// Raises `Workbook_BeforeClose` in one of the [other workbooks](Self::other_files): whether a handler set Cancel.
    pub fn before_other_closes(&self, id: u64) -> bool {
        self.other_session(id).is_some_and(|session| {
            session.try_borrow_mut().is_ok_and(|mut session| session.notify_before_close())
        })
    }

    /// [Saves](Self::save_as) one of the [other workbooks](Self::other_files). `drop_macros`: as
    /// [`Self::save_without_macros`].
    pub fn save_other_as(
        &self,
        id: u64,
        full_name: &str,
        format: SpreadsheetFormat,
        drop_macros: bool,
        write: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let session = self.other_session(id).ok_or("The workbook has closed.")?;
        let mut session = session.try_borrow_mut().map_err(|_| "A macro is using the workbook.")?;
        let saved = save_session(&self.runtime(), id, &mut session, full_name, (format.into(), drop_macros), write);
        if saved == Ok(true) {
            self.state.borrow_mut().shelf.saved(id, &session, Some(format));
        }
        saved
    }

    fn other_session(&self, id: u64) -> Option<std::rc::Rc<std::cell::RefCell<HostSession>>> {
        self.runtime().session_of(id)
    }
}

/// The workbook format that a file's extension names.
pub(crate) fn format_of(full_name: &str) -> Option<SpreadsheetFormat> {
    match SaveFormat::of_file(full_name)? {
        SaveFormat::Spreadsheet(format) => Some(format),
        _ => None,
    }
}

/// Writes the workbook of `session` as the file `full_name` and gives it that name and place. `Ok(false)` when a
/// BeforeSave handler cancelled the save.
fn save_session(
    runtime: &HostRuntime,
    workbook: u64,
    session: &mut HostSession,
    full_name: &str,
    (format, drop_macros): (SaveFormat, bool),
    write: impl FnOnce(&[u8]) -> Result<(), String>,
) -> Result<bool, String> {
    let name = full_name.rsplit(['/', '\\']).next().unwrap_or(full_name);
    // Excel refuses a file whose name says another format.
    let macro_enabled = !matches!(format, SaveFormat::Spreadsheet(format) if !format.macro_enabled());
    if SaveFormat::of_file(full_name) != Some(format) {
        let extension = match format {
            SaveFormat::Spreadsheet(format) => format.extension(),
            _ => "xlsb",
        };
        return Err(format!("{name} is not a name for an .{extension} file. DNA Calc saves .xlsx, .xlsm, .xltx, .xltm and .xlam files."));
    }
    let mut bytes = Vec::new();
    let policy = SavePolicy {
        format,
        relocation: session.relocation_to(full_name),
        drop_macros,
        ..SavePolicy::default()
    };
    let written = match session.save_under(&policy, &mut bytes, full_name, macro_enabled) {
        Err(SaveFailed::Cancelled) => return Ok(false),
        Err(error) => Err(error.to_string()),
        Ok(_) => write(&bytes),
    };
    if written.is_ok() && session.host().calculate_before_save() && session.calc_mode() == CalcMode::Manual {
        // The calculation before a save is the application's (Excel, probe P06).
        runtime.calculate_beside(workbook, &SkinIntent::Recalculate, None);
    }
    if written.is_err() {
        session.take_back_file();
    }
    session.notify_after_save(written.is_ok());
    written?;
    if session.file_location() != Some(full_name) {
        session.set_file_identity(name, macro_enabled);
        session.set_file_location(full_name.to_owned());
        recalculate(session);
    }
    session.file_was_written(&bytes);
    session.set_saved(true);
    Ok(true)
}

/// A workbook's name and folder are read by its formulas (`CELL("filename")`); giving it new ones
/// stops the calculation that was running.
fn recalculate(session: &mut calc_host::HostSession) {
    if session.calc_mode() != CalcMode::Manual {
        session.dispatch(SkinIntent::Recalculate);
    }
}

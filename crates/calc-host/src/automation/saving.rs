//! A workbook's file as a macro and a program see it: `Workbook.Save`, `SaveAs`, `SaveCopyAs`, `Saved` and
//! `FileFormat` (dc-jiaqa, dc-nqe35). A macro's files are those that VBA's own file statements reach
//! ([`AutomationHost::workbook_files`]); a program's are the ones of its application.

use super::*;
use crate::text_file::{TextFormat, write_text_file};
use crate::{SaveFormat, SavePolicy, SessionCommand, SpreadsheetFormat, WorkbookCommand};
use InvokeKind::{Get, Method, Put};

/// Where workbooks are written.
pub trait WorkbookFiles {
    /// `path` in full: Excel reads a relative one from its current folder.
    fn full_path(&self, path: &str) -> String;
    fn exists(&self, path: &str) -> bool;
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError>;
    /// The file `path` as the macro may read it. `None` where the macro has no files of its own.
    fn read(&self, _path: &str) -> Option<Result<Vec<u8>, AutoError>> {
        None
    }
    /// Whether these are the files of an add-in's own code or of another program, which run with the person's rights.
    /// They save and close any open workbook. A macro's files are those of its own workbook.
    fn of_program(&self) -> bool {
        false
    }
    /// How a macro names the workbook file that the program has as `path`.
    fn shown_path(&self, path: &str) -> String {
        path.to_owned()
    }
    /// The program's path for the workbook file that a macro names `path`.
    fn program_path(&self, path: String) -> String {
        path
    }
}

impl WorkbookAutomation {
    pub(super) fn register_saving(handlers: &mut Handlers<Self>) {
        for (member, kind) in
            [("Save", Method), ("SaveAs", Method), ("SaveCopyAs", Method), ("Saved", Get), ("Saved", Put), ("FileFormat", Get)]
        {
            handlers.on("Workbook", member, kind, Self::own_file);
        }
        // The whole workbook, or, as a text file, this sheet of it.
        handlers.on("Worksheet", "SaveAs", Method, |m, t, c| {
            if c.args.len() > 10 {
                return Err(geometry::bad_count());
            }
            let AutoValue::Object(book) = m.invoke_named(t, "Parent", Get, &[])? else { return Err(geometry::type_mismatch()) };
            let before = m.invoke_named(&book, "ActiveSheet", Get, &[])?;
            m.invoke_named(t, "Activate", Method, &[])?;
            // What follows the sixth is of the list of recent files and of text files' code pages.
            let saved = m.invoke_named(&book, "SaveAs", Method, &c.args[..c.args.len().min(6)]);
            // The sheet that was active stays so (Excel 16.0.20729).
            if let AutoValue::Object(before) = before {
                m.invoke_named(&before, "Activate", Method, &[])?;
            }
            saved
        });
    }

    fn own_file(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let host = self.host.clone();
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let reply = book_file(&self.runtime(), host.workbook_files().unwrap_or(&NoFiles), session, meta.workbook, call)?;
            self.context_changed(session);
            Ok(reply)
        })
    }
}

impl WorkbookAutomation {
    /// The files of an add-in or another program, where the caller is one.
    pub(super) fn program_files(&self) -> Option<&dyn WorkbookFiles> {
        self.host.workbook_files().filter(|files| files.of_program())
    }

    /// One of the members above on another open workbook, for an add-in or another program.
    pub(super) fn foreign_file(&self, files: &dyn WorkbookFiles, book: &super::books::Listed, call: &Call<'_>) -> Reply {
        let session = self.runtime().session_of(book.id).ok_or(AutoError::Disconnected)?;
        let mut session = session.try_borrow_mut().map_err(|_| super::busy())?;
        let reply = book_file(&self.runtime(), files, &mut session, book.id, call)?;
        if let Some(handle) = &book.automation {
            handle.session_changed(&session);
        }
        Ok(reply)
    }
}

/// A host without files.
struct NoFiles;

impl WorkbookFiles for NoFiles {
    fn full_path(&self, path: &str) -> String {
        path.to_owned()
    }
    fn exists(&self, _: &str) -> bool {
        false
    }
    fn write(&self, _: &str, _: &[u8]) -> Result<(), AutoError> {
        Err(AutoError::not_modelled("Saving a workbook from a macro where the macro has no files", "dc-6gb1m"))
    }
}

/// One of the members above, on workbook `id` whose session is lent.
pub(super) fn book_file(
    runtime: &HostRuntime, files: &dyn WorkbookFiles, session: &mut HostSession, id: u64, call: &Call<'_>,
) -> Reply {
    match (call.member.name.as_str(), call.member.invoke) {
        ("Saved", Get) => {
            no_args(call)?;
            Ok(AutoValue::Bool(session.is_saved()))
        }
        ("Saved", _) => {
            let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
            session.set_saved(geometry::boolean(value)?);
            runtime.publish(Actor::Macro, RuntimeEvent::Saved { workbook: id });
            Ok(AutoValue::Empty)
        }
        ("FileFormat", _) => {
            no_args(call)?;
            if let Some(text) = runtime.text_file(id) {
                return Ok(AutoValue::I4(text.number()));
            }
            let format = format_of(session);
            FORMATS.iter().find(|(.., known)| *known == format).map(|(number, ..)| AutoValue::I4(*number as i32))
                .ok_or_else(|| AutoError::not_modelled("Workbook.FileFormat of this kind of file", "dc-oxh8w.75"))
        }
        _ => save(runtime, files, session, id, call),
    }
}

/// The file's own format, which `SaveAs` may have changed since the workbook was read.
fn format_of(session: &HostSession) -> SaveFormat {
    known_extension(session.file_full_name())
        .map_or(SaveFormat::Spreadsheet(session.host().loaded().spreadsheet_format()), |(.., format)| *format)
}

fn wrong_extension() -> AutoError {
    AutoError::excel(
        1004,
        "This extension can not be used with the selected file type. Change the file extension in the File name text \
         box or select a different file type by changing the Save as type.",
    )
}

/// The format of the file `destination` that a closing workbook is saved to. As with `SaveAs` without a format, a
/// name that stands for another format than the workbook's own is refused.
pub fn closing_format(session: &HostSession, destination: &str) -> Result<SaveFormat, AutoError> {
    let own = format_of(session);
    match known_extension(destination) {
        Some((.., format)) if *format != own => Err(wrong_extension()),
        _ => Ok(own),
    }
}

/// `Workbook.Save`, `SaveAs` and `SaveCopyAs`.
fn save(runtime: &HostRuntime, files: &dyn WorkbookFiles, session: &mut HostSession, id: u64, call: &Call<'_>) -> Reply {
    let how = call.member.name.as_str();
    let own = files.shown_path(session.file_full_name());
    let on_disk = !book_path(&own).is_empty();
    let current = format_of(session);
    let read_only = runtime.is_read_only(id);
    let mut text = runtime.text_file(id);
    let mut password = None;
    let (path, format) = match how {
        "Save" => {
            no_args(call)?;
            if !on_disk {
                return Err(AutoError::excel(
                    1004,
                    "Workbook.Save: this workbook has no file yet. Give it one with Workbook.SaveAs",
                ));
            }
            (own.clone(), current)
        }
        _ => {
            let given = match call.arg(0) {
                AutoValue::Text(_) => call.arg(0).as_text().expect("it is text"),
                AutoValue::Missing if how == "SaveAs" && on_disk => own.clone(),
                _ => return Err(geometry::type_mismatch()),
            };
            let mut path = files.full_path(&given);
            let asked = if how == "SaveAs" { call.arg(1) } else { &AutoValue::Missing };
            // Password, WriteResPassword, ReadOnlyRecommended, CreateBackup and AccessMode. What follows them says
            // nothing about a workbook's file.
            let plain = |at: usize| match call.arg(at) {
                AutoValue::Missing | AutoValue::Empty | AutoValue::Bool(false) => true,
                AutoValue::Text(text) => at < 4 && text.to_string_lossy().is_empty(),
                value => at == 6 && geometry::integer(value).is_ok_and(|mode| mode == 1),
            };
            if how == "SaveCopyAs" && call.args.len() > 1 || call.args.len() > 13 {
                return Err(geometry::bad_count());
            }
            if !(3..7).all(plain) {
                return Err(AutoError::not_modelled("Workbook.SaveAs with a password to write, a backup or sharing", "dc-oxh8w.75"));
            }
            if !plain(2) {
                password = Some(call.arg(2).as_text().ok_or_else(geometry::type_mismatch)?);
            }
            let format = match asked {
                AutoValue::Missing | AutoValue::Empty => current,
                number => {
                    let number = geometry::integer(number)?;
                    text = TextFormat::new(number);
                    if text.is_some() { current } else { file_format(number)? }
                }
            };
            match known_extension(&path) {
                _ if how == "SaveCopyAs" => {}
                // A text file keeps the extension it is given, whatever it is.
                None if text.is_some() => {
                    if !book_name(&path).contains('.') {
                        path.push('.');
                        path.push_str(text.map_or("txt", TextFormat::extension));
                    }
                }
                Some((.., known)) if *known == format && text.is_none() => {}
                Some(_) => {
                    return Err(wrong_extension());
                }
                None => {
                    path.push('.');
                    path.push_str(extension_of(format));
                }
            }
            (path, format)
        }
    };
    let same = path.eq_ignore_ascii_case(&own);
    if same && read_only && how != "SaveCopyAs" {
        return Err(AutoError::excel(1004, format!("Cannot access read-only document '{}'.", book_name(&own))));
    }
    // Excel asks whether to replace a file. There is no one to ask.
    if !same && how == "SaveAs" && runtime.display_alerts() && files.exists(&path) {
        return Err(AutoError::excel(
            1004,
            format!("'{path}' exists. Set Application.DisplayAlerts to False to replace it"),
        ));
    }
    if let Some(password) = password {
        session.change_book_settings(|settings| settings.password = Some(calc_doc::BookPassword(password)));
    }
    let policy = SavePolicy {
        format,
        // Excel asks whether to leave the macros out. With nobody asked it does. A text file has none anyway.
        drop_macros: text.is_some() || !runtime.display_alerts(),
        relocation: on_disk.then(|| session.relocation_to(&files.program_path(path.clone()))).flatten(),
        ..SavePolicy::default()
    };
    let macros = |session: &crate::HostSession| match format {
        SaveFormat::Spreadsheet(format) if text.is_none() => format.macro_enabled(),
        _ => session.host().model().definitions().macro_enabled(),
    };
    let mut bytes = Vec::new();
    let outcome = if how == "SaveCopyAs" {
        session.save_copy(&policy, &mut bytes)
    } else {
        let full_name = if same { session.file_full_name().to_owned() } else { files.program_path(path.clone()) };
        session.save_under(&policy, &mut bytes, &full_name, macros(session))
    };
    if outcome.is_ok() && session.host().calculate_before_save() && session.calc_mode() == crate::CalcMode::Manual {
        // The calculation before a save is the application's (probe P06).
        runtime.calculate_beside(id, &crate::SkinIntent::Recalculate, None);
    }
    if let Err(why) = outcome {
        // A handler that cancels a save leaves the macro without an error (Excel 16.0.20729, EventQuestions).
        if matches!(why, crate::SaveFailed::Cancelled) {
            return Ok(AutoValue::Empty);
        }
        if how != "SaveCopyAs" {
            session.notify_after_save(false);
        }
        return Err(AutoError::excel(1004, format!("Workbook.{how}: {why}")));
    }
    // The save above did what comes with every save: its events, and the calculation before it.
    if let Some(format) = text {
        let sheet = session.selected_sheet().unwrap_or_else(|| session.host().sheets()[0].id());
        // Without `Local:=True` a macro writes the file as US English shows the cells (Excel 16.0.20729).
        let region = session.host().options().locale;
        let local = how == "SaveAs" && matches!(call.arg(11), AutoValue::Bool(true));
        let list = region.filter(|_| local).and_then(|region| region.list_separator.chars().next());
        let written = session.shown_in(if local { region } else { crate::FormatProfile::for_culture("en-US") }, |host| {
            write_text_file(host, sheet, format, list)
        });
        bytes = match written {
            Ok(bytes) => bytes,
            Err(why) => {
                session.take_back_file();
                session.notify_after_save(false);
                return Err(AutoError::excel(1004, format!("Workbook.{how}: {why}")));
            }
        };
    }
    let written = files.write(&path, &bytes);
    if how == "SaveCopyAs" {
        return written.map(|()| AutoValue::Empty);
    }
    if written.is_ok() {
        // A sheet saved as a text file takes the file's name, as it has when the file is opened (Excel 16.0.20625).
        if text.is_some() && how == "SaveAs" {
            let sheet = session.selected_sheet().unwrap_or_else(|| session.host().sheets()[0].id());
            let name = crate::text_file::sheet_name(&path);
            // The name stays where another sheet has the new one or the workbook's structure is protected.
            session.execute(SessionCommand::Command(WorkbookCommand::Sheet {
                sheet: Some(sheet),
                change: crate::SheetChange::Rename { name },
            }));
        }
        if !same {
            let (macros, place) = (macros(&session), files.program_path(path.clone()));
            // The save gave the workbook its new name where a formula reads it.
            let named = session.file_location() == Some(place.as_str());
            session.set_file_identity(book_name(&path), macros);
            session.set_file_location(place);
            runtime.set_book_read_only(id, false);
            // Formulas read the workbook's name and folder, and the new ones stopped a calculation that was running.
            if !named && session.calc_mode() != crate::CalcMode::Manual {
                session.dispatch(crate::SkinIntent::Recalculate);
            }
        }
        session.file_was_written(&bytes);
        runtime.set_text_file(id, text);
        if how == "SaveAs" && matches!(call.arg(8), AutoValue::Bool(true)) {
            runtime.app.recent_files.borrow_mut().add(session.file_full_name());
        }
        session.set_saved(true);
        runtime.publish(Actor::Macro, RuntimeEvent::Saved { workbook: id });
    }
    if written.is_err() {
        session.take_back_file();
    }
    session.notify_after_save(written.is_ok());
    written.map(|()| AutoValue::Empty)
}

static FORMATS: [(i64, &str, SaveFormat); 6] = [
    (50, "xlsb", SaveFormat::Xlsb),
    (51, "xlsx", SaveFormat::Spreadsheet(SpreadsheetFormat::Xlsx)),
    (52, "xlsm", SaveFormat::Spreadsheet(SpreadsheetFormat::Xlsm)),
    (53, "xltm", SaveFormat::Spreadsheet(SpreadsheetFormat::Xltm)),
    (54, "xltx", SaveFormat::Spreadsheet(SpreadsheetFormat::Xltx)),
    (55, "xlam", SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam)),
];

/// The `XlFileFormat` number of a workbook's file: its extension says it, else what the file holds.
pub(super) fn format_number(name: &str, host: &crate::HostState) -> Option<i64> {
    let own = known_extension(name).map_or(SaveFormat::Spreadsheet(host.loaded().spreadsheet_format()), |(.., format)| *format);
    FORMATS.iter().find(|(.., known)| *known == own).map(|(number, ..)| *number)
}

/// The format that the extension of `path` stands for.
fn known_extension(path: &str) -> Option<&'static (i64, &'static str, SaveFormat)> {
    let (_, extension) = book_name(path).rsplit_once('.')?;
    FORMATS.iter().find(|(_, known, _)| known.eq_ignore_ascii_case(extension))
}

/// The format of an `XlFileFormat` number.
fn file_format(number: i64) -> Result<SaveFormat, AutoError> {
    FORMATS
        .iter()
        .find(|(known, ..)| *known == number)
        .map(|(.., format)| *format)
        .ok_or_else(|| AutoError::not_modelled(format!("Workbook.SaveAs FileFormat {number}"), "dc-oxh8w.75"))
}

fn extension_of(format: SaveFormat) -> &'static str {
    FORMATS.iter().find(|(.., known)| *known == format).map_or("xlsx", |(_, extension, _)| extension)
}

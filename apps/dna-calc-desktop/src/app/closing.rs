//! Closing the window, or `Application.Quit`, with a changed workbook (dc-dac89, dc-4ov5z): as in
//! Excel, the person is asked Save, Don't Save or Cancel, and Save writes the file first (asking
//! where when the workbook has none). An unchanged workbook closes at once. The question is the
//! program's, never the page's: a page that has stopped answering cannot keep the window open.
use super::App;
use calc_host::{SaveFormat, SavePolicy, SpreadsheetFormat};
use calc_platform_desktop::dialogs::{self, Buttons, FileFilter, Pressed};
use std::path::{Path, PathBuf};

/// The title the questions carry.
const TITLE: &str = "DNA Calc";

/// What closing finds in the workbook on show.
enum Closing {
    /// Nothing to ask: it has not changed since it was opened or saved.
    Unchanged,
    Changed(ChangedBook),
    /// A calculation, a macro or an add-in holds the workbook and pumps messages meanwhile: it can be
    /// neither read nor saved until that returns.
    Busy,
}

/// A changed workbook, as the question and Save need it.
struct ChangedBook {
    /// The workbook's name, as the question shows it (`Book1`, `Sales.xlsx`).
    title: String,
    /// The name Save As offers: the workbook's, with the extension Save writes.
    name: String,
    /// The file Save writes without asking: the one the workbook was opened from or last saved to,
    /// when it has the extension Save writes (a `.xls` or `.xlsb` is saved as a new file instead).
    location: Option<PathBuf>,
    format: SpreadsheetFormat,
}

impl App {
    /// Whether the window may close (its `WM_CLOSE`): `false` keeps it open.
    pub(super) fn may_close(&self) -> bool {
        self.closes(true)
    }

    /// `Application.Quit` (dc-4ov5z): with `DisplayAlerts` on, the same question as closing the window,
    /// whose Cancel keeps the program running; with it off, the changes are discarded unasked, as
    /// Excel's `Quit` does.
    pub(super) fn may_quit(&self) -> bool {
        self.closes(calc_host::automation::HostRuntime::thread_default().display_alerts())
    }

    /// Raises `Workbook_BeforeClose`, whose Cancel keeps the workbook open, then (when `ask`) asks
    /// about a changed workbook, as Excel does in that order.
    fn closes(&self, ask: bool) -> bool {
        if self.before_close_cancelled() == Some(true) {
            self.flush_events();
            return false;
        }
        if !ask {
            return true;
        }
        match self.closing() {
            Closing::Unchanged => true,
            Closing::Busy => {
                dialogs::message(
                    self.frame,
                    TITLE,
                    "DNA Calc is busy: a calculation or a macro is still running.\n\nClose without saving your changes?",
                    Buttons::YesNo,
                    true,
                ) == Pressed::Yes
            }
            Closing::Changed(book) => match dialogs::message(
                self.frame,
                TITLE,
                &format!("Want to save your changes to '{}'?", book.title),
                Buttons::SaveDontSaveCancel,
                false,
            ) {
                Pressed::Yes => self.save_before_close(&book),
                Pressed::No => true,
                Pressed::Ok | Pressed::Cancel => false,
            },
        }
    }

    /// Raises `Workbook_BeforeClose` in the workbook on show: whether a handler set Cancel, or `None`
    /// while the workbook is busy (the question that follows then says so).
    fn before_close_cancelled(&self) -> Option<bool> {
        let skin = self.skin.try_borrow().ok()?;
        if let Some(primary) = skin.primary() {
            let host = primary.host();
            host.edited()?;
            return Some(host.with_session(calc_skin::SelectionCause::Open, |session| {
                session.notify_before_close()
            }));
        }
        drop(skin);
        let mut server = self.server.try_borrow_mut().ok()?;
        if server.book().shared_session().try_borrow_mut().is_err() {
            return None;
        }
        Some(server.book_mut().with_automation_session(|session| session.notify_before_close()))
    }

    /// The workbook on show: Classic's when the new page is connected, else the old page's server's.
    fn closing(&self) -> Closing {
        let Ok(skin) = self.skin.try_borrow() else {
            return Closing::Busy;
        };
        if let Some(primary) = skin.primary() {
            let host = primary.host();
            return match host.edited() {
                None => Closing::Busy,
                Some(false) => Closing::Unchanged,
                Some(true) => host.with_session(calc_skin::SelectionCause::Open, |session| {
                    let format = session.host().loaded().spreadsheet_format();
                    let name = session
                        .host()
                        .model()
                        .definitions()
                        .workbook_name()
                        .unwrap_or("Book1")
                        .to_owned();
                    Closing::Changed(changed_book(&name, session.file_location(), format))
                }),
            };
        }
        drop(skin);
        let Ok(server) = self.server.try_borrow() else {
            return Closing::Busy;
        };
        let book = server.book();
        if !book.changed() {
            return Closing::Unchanged;
        }
        let session = book.shared_session();
        let Ok(session) = session.try_borrow() else {
            return Closing::Busy;
        };
        Closing::Changed(changed_book(book.name(), session.file_location(), book.output_format()))
    }

    /// Saves `book` before the window closes, asking where when it has no file. Whether it may close:
    /// a cancelled Save As, a save a `BeforeSave` handler cancelled and a failed write keep it open.
    fn save_before_close(&self, book: &ChangedBook) -> bool {
        let path = match &book.location {
            Some(path) => path.clone(),
            None => {
                let filters = [save_filter(book.format)];
                match dialogs::save_file_named(
                    self.frame,
                    "Save As",
                    &filters,
                    &book.name,
                    book.format.extension(),
                ) {
                    Ok(Some(path)) => path,
                    Ok(None) => return false,
                    Err(why) => return self.not_saved(&why),
                }
            }
        };
        match self.save_to(&path, book.format) {
            Ok(()) => true,
            Err(why) => self.not_saved(&why),
        }
    }

    /// Writes the workbook on show to `path` in `format`.
    fn save_to(&self, path: &Path, format: SpreadsheetFormat) -> Result<(), String> {
        let policy = SavePolicy {
            format: SaveFormat::Spreadsheet(format),
            ..SavePolicy::default()
        };
        let bytes = {
            let skin = self.skin.try_borrow().map_err(|_| busy())?;
            match skin.primary() {
                Some(primary) => {
                    let host = primary.host();
                    host.edited().ok_or_else(busy)?;
                    host.with_session(calc_skin::SelectionCause::Open, |session| {
                        let mut bytes = Vec::new();
                        session
                            .save(&policy, &mut bytes)
                            .map(|_| bytes)
                            .map_err(|failure| failure.to_string())
                    })?
                }
                None => {
                    drop(skin);
                    let mut server = self.server.try_borrow_mut().map_err(|_| busy())?;
                    server.book_mut().save()?.0
                }
            }
        };
        write_replacing(path, &bytes)
    }

    /// Tells the person the workbook was not saved; the window stays open.
    fn not_saved(&self, why: &str) -> bool {
        dialogs::message(
            self.frame,
            TITLE,
            &format!("The workbook was not saved: {why}"),
            Buttons::Ok,
            true,
        );
        false
    }
}

fn busy() -> String {
    "DNA Calc is busy: a calculation or a macro is still running".to_owned()
}

/// The workbook named `name`, whose file (if any) is `location`, saved in `format`.
fn changed_book(name: &str, location: Option<&str>, format: SpreadsheetFormat) -> ChangedBook {
    let extension = format.extension();
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let location = location.map(PathBuf::from).filter(|path| {
        path.extension()
            .and_then(|found| found.to_str())
            .is_some_and(|found| found.eq_ignore_ascii_case(extension))
    });
    ChangedBook {
        title: name.to_owned(),
        name: format!("{stem}.{extension}"),
        location,
        format,
    }
}

/// The Save As dialog's one choice: the format Save writes.
fn save_filter(format: SpreadsheetFormat) -> FileFilter<'static> {
    match format {
        SpreadsheetFormat::Xlsm => FileFilter {
            name: "Excel Macro-Enabled Workbook (*.xlsm)",
            patterns: "*.xlsm",
        },
        SpreadsheetFormat::Xltx => FileFilter {
            name: "Excel Template (*.xltx)",
            patterns: "*.xltx",
        },
        SpreadsheetFormat::Xltm => FileFilter {
            name: "Excel Macro-Enabled Template (*.xltm)",
            patterns: "*.xltm",
        },
        SpreadsheetFormat::Xlam => FileFilter {
            name: "Excel Add-in (*.xlam)",
            patterns: "*.xlam",
        },
        SpreadsheetFormat::Xlsx => FileFilter {
            name: "Excel Workbook (*.xlsx)",
            patterns: "*.xlsx",
        },
    }
}

/// Writes `bytes` beside `path` and then puts them in its place, so a failed write leaves the file
/// that was there.
fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".dnacalc-saving");
    let temporary = PathBuf::from(temporary);
    std::fs::write(&temporary, bytes).map_err(|why| format!("{}: {why}", path.display()))?;
    std::fs::rename(&temporary, path).map_err(|why| {
        let _ = std::fs::remove_file(&temporary);
        format!("{}: {why}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::{changed_book, write_replacing};
    use calc_host::SpreadsheetFormat;

    /// Native-only: the desktop program's close question; Save writes to the file it came from only
    /// when that file has the extension Save writes.
    #[test]
    fn save_writes_the_file_it_came_from_only_in_its_own_format() {
        let opened = changed_book("Sales.xlsx", Some("C:\\Work\\Sales.xlsx"), SpreadsheetFormat::Xlsx);
        assert_eq!(opened.title, "Sales.xlsx");
        assert_eq!(opened.location.as_deref(), Some(std::path::Path::new("C:\\Work\\Sales.xlsx")));
        let binary = changed_book("Sales.xlsb", Some("C:\\Work\\Sales.xlsb"), SpreadsheetFormat::Xlsx);
        assert_eq!(binary.name, "Sales.xlsx");
        assert!(binary.location.is_none(), "an .xlsb is saved as a new .xlsx, never over itself");
        let new = changed_book("Book1", None, SpreadsheetFormat::Xlsm);
        assert_eq!((new.title.as_str(), new.name.as_str()), ("Book1", "Book1.xlsm"));
        assert!(new.location.is_none());
    }

    /// Native-only: writes files. A save replaces the file and leaves nothing beside it.
    #[test]
    fn a_save_replaces_the_file_and_leaves_nothing_beside_it() {
        let folder = std::env::temp_dir().join(format!("dnacalc-closing-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("Book1.xlsx");
        std::fs::write(&path, b"before").unwrap();
        write_replacing(&path, b"after").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"after");
        let left: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(left, vec![std::ffi::OsString::from("Book1.xlsx")]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

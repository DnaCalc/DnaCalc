//! The workbook's file in DNA Calc's window: Save, Save As and Open, asked by Classic's page
//! (`desktop:file.save`, `desktop:file.save-as`, `desktop:file.open`) and by closing the window
//! (dc-dac89, dc-7e5b6). The program shows its own dialogs and writes the file itself, so a saved
//! workbook goes back to the file it came from, as in Excel.
use super::App;
use calc_host::SpreadsheetFormat;
use calc_platform_desktop::dialogs::{self, Buttons, FileFilter};
use std::path::{Path, PathBuf};

/// The title the program's messages carry.
pub(super) const TITLE: &str = "DNA Calc";

/// The workbook on show, as Save sees it.
pub(super) struct ShownFile {
    /// The workbook's name, as Excel shows it (`Book1`, `Sales.xlsx`).
    pub(super) title: String,
    /// The file it was opened from or last saved to, when the program knows it.
    pub(super) location: Option<PathBuf>,
    /// The format Save writes.
    pub(super) format: SpreadsheetFormat,
    /// Whether it changed since it was opened or last saved.
    pub(super) unsaved: bool,
    /// Classic's page shows it (else the old page's worker holds it).
    classic: bool,
}

impl ShownFile {
    /// The file Save writes without asking: the one the workbook came from, when Save writes that
    /// file's format (an `.xls` or `.xlsb` is saved as a new file instead).
    fn saved_in_place(&self) -> Option<PathBuf> {
        self.location.clone().filter(|path| format_of(path) == Some(self.format))
    }

    /// The name Save As offers: the workbook's, with the extension Save writes, in its folder.
    fn offered_name(&self) -> String {
        let stem = self.title.rsplit_once('.').map_or(self.title.as_str(), |(stem, _)| stem);
        let name = format!("{stem}.{}", self.format.extension());
        match self.location.as_ref().and_then(|path| path.parent()) {
            Some(folder) if !folder.as_os_str().is_empty() => folder.join(name).to_string_lossy().into_owned(),
            _ => name,
        }
    }
}

/// The workbook a dialog-free step could not read: a calculation, a macro or an add-in holds it and
/// pumps messages meanwhile.
pub(super) fn busy() -> String {
    "DNA Calc is busy: a calculation or a macro is still running".to_owned()
}

/// What the page sends after a person chose a file in the program's Open dialog: the page opens it
/// as its own file input does, and the program then knows where the file is.
#[derive(Clone)]
pub(super) struct PendingOpen {
    /// The workbook on show when the person chose the file.
    from: Option<calc_skin::WorkbookId>,
    name: String,
    path: PathBuf,
}

impl App {
    /// A command Classic's page asked of the program (`desktop:<command>`).
    pub(super) fn desktop_command(&self, command: &str) {
        let done = match command {
            "file.open" => self.open_command(),
            "file.save" => self.save_shown(false).map(drop),
            "file.save-as" => self.save_shown(true).map(drop),
            other => Err(format!("DNA Calc has no command {other:?}")),
        };
        if let Err(why) = done {
            self.tell(&why);
        }
    }

    /// The workbook on show: Classic's when the new page is connected, else the old page's
    /// worker's. `None` while it is busy.
    pub(super) fn shown_file(&self) -> Option<ShownFile> {
        let skin = self.skin.try_borrow().ok()?;
        if let Some(primary) = skin.primary() {
            let file = primary.host().file()?;
            return Some(ShownFile {
                title: file.name,
                location: file.location.map(PathBuf::from),
                format: file.format,
                unsaved: file.unsaved,
                classic: true,
            });
        }
        drop(skin);
        let server = self.server.try_borrow().ok()?;
        let book = server.book();
        let session = book.shared_session();
        let location = session.try_borrow().ok()?.file_location().map(PathBuf::from);
        Some(ShownFile {
            title: book.name().to_owned(),
            location,
            format: book.output_format(),
            unsaved: book.changed(),
            classic: false,
        })
    }

    /// Save (`save_as` false: to the file the workbook came from, asking where only when it has
    /// none) or Save As. `Ok(false)` when the person cancelled the dialog or a `BeforeSave` handler
    /// cancelled the save.
    pub(super) fn save_shown(&self, save_as: bool) -> Result<bool, String> {
        let file = self.shown_file().ok_or_else(busy)?;
        let path = match (!save_as).then(|| file.saved_in_place()).flatten() {
            Some(path) => path,
            None => {
                // Classic saves either format; the old page's worker saves its own.
                let mut filters = vec![save_filter(file.format)];
                if file.classic {
                    for other in [SpreadsheetFormat::Xlsx, SpreadsheetFormat::Xlsm] {
                        if other != file.format {
                            filters.push(save_filter(other));
                        }
                    }
                }
                match dialogs::save_file_named(
                    self.frame,
                    "Save As",
                    &filters,
                    &file.offered_name(),
                    file.format.extension(),
                )? {
                    Some(path) => path,
                    None => return Ok(false),
                }
            }
        };
        let format = match format_of(&path) {
            Some(chosen) if file.classic => chosen,
            _ => file.format,
        };
        self.write_shown(&path, format)
    }

    /// Writes the workbook on show to `path` in `format`; it then has that name and place.
    fn write_shown(&self, path: &Path, format: SpreadsheetFormat) -> Result<bool, String> {
        let full_name = path.to_string_lossy().into_owned();
        let classic = {
            let skin = self.skin.try_borrow().map_err(|_| busy())?;
            match skin.primary() {
                Some(primary) => {
                    let host = primary.host();
                    host.file().ok_or_else(busy)?;
                    Some(host.save_as(&full_name, format, |bytes| write_replacing(path, bytes)))
                }
                None => None,
            }
        };
        if let Some(saved) = classic {
            // Its name and folder changed: the object model and the COM registration follow.
            if saved == Ok(true) {
                self.classic_seen.replace(None);
                self.sync_classic_automation();
            }
            return saved;
        }
        {
            let mut server = self.server.try_borrow_mut().map_err(|_| busy())?;
            let (bytes, _) = server.book_mut().save()?;
            write_replacing(path, &bytes)?;
            server.set_file_location(full_name);
        }
        self.publish_workbook();
        Ok(true)
    }

    /// Open: the program's dialog, then the page opens the chosen workbook (asking first, in the
    /// page, when the one on show has changes), and the program records where its file is.
    fn open_command(&self) -> Result<(), String> {
        let Some(path) = dialogs::open_file(
            self.frame,
            "Open",
            &[FileFilter {
                name: "Excel workbooks",
                patterns: "*.xlsx;*.xlsm;*.xlsb;*.xltx;*.xltm;*.xls",
            }],
        )?
        else {
            return Ok(());
        };
        let opened = super::read_open_file(&path)?;
        let from = self.shown_workbook();
        *self.pending_open.borrow_mut() = Some(PendingOpen {
            from,
            name: opened.name.clone(),
            path,
        });
        self.post_in_order(0, &format!("desktop:open:{}", opened.name), Some(&opened.bytes), true);
        Ok(())
    }

    /// Classic's workbook identity, or `None` while busy or when the old page is shown.
    fn shown_workbook(&self) -> Option<calc_skin::WorkbookId> {
        let skin = self.skin.try_borrow().ok()?;
        skin.primary()?.host().workbook_id()
    }

    /// After a page message: when the page has opened the file the person chose in the program's
    /// Open dialog, the workbook learns where its file is (Save then writes there).
    pub(super) fn settle_pending_open(&self) {
        let Some(pending) = self.pending_open.borrow().clone() else {
            return;
        };
        let Some(now) = self.shown_workbook() else {
            return;
        };
        if Some(now) == pending.from {
            return;
        }
        self.pending_open.borrow_mut().take();
        let skin = self.skin.borrow();
        if let Some(primary) = skin.primary()
            && primary.host().file().is_some_and(|file| file.name == pending.name)
        {
            primary.host().set_file_location(pending.path.to_string_lossy().into_owned());
        }
    }

    /// Tells the person something went wrong.
    pub(super) fn tell(&self, why: &str) {
        dialogs::message(self.frame, TITLE, why, Buttons::Ok, true);
    }
}

/// The format a file's extension names.
fn format_of(path: &Path) -> Option<SpreadsheetFormat> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    [
        SpreadsheetFormat::Xlsx,
        SpreadsheetFormat::Xlsm,
        SpreadsheetFormat::Xltx,
        SpreadsheetFormat::Xltm,
        SpreadsheetFormat::Xlam,
    ]
    .into_iter()
    .find(|format| format.extension() == extension)
}

/// The Save As dialog's choice for `format`.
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
    use super::{ShownFile, format_of, write_replacing};
    use calc_host::SpreadsheetFormat;
    use std::path::{Path, PathBuf};

    fn shown(title: &str, location: Option<&str>, format: SpreadsheetFormat) -> ShownFile {
        ShownFile {
            title: title.to_owned(),
            location: location.map(PathBuf::from),
            format,
            unsaved: true,
            classic: true,
        }
    }

    /// Native-only: the desktop program's Save. It writes to the file the workbook came from only
    /// when that file has the format Save writes, and Save As offers the name in the file's folder.
    #[test]
    fn save_writes_the_file_it_came_from_only_in_its_own_format() {
        let opened = shown("Sales.xlsx", Some("C:\\Work\\Sales.xlsx"), SpreadsheetFormat::Xlsx);
        assert_eq!(opened.saved_in_place().as_deref(), Some(Path::new("C:\\Work\\Sales.xlsx")));
        let binary = shown("Sales.xlsb", Some("C:\\Work\\Sales.xlsb"), SpreadsheetFormat::Xlsx);
        assert!(binary.saved_in_place().is_none(), "an .xlsb is saved as a new .xlsx, never over itself");
        assert_eq!(binary.offered_name(), "C:\\Work\\Sales.xlsx");
        let new = shown("Book1", None, SpreadsheetFormat::Xlsm);
        assert!(new.saved_in_place().is_none());
        assert_eq!(new.offered_name(), "Book1.xlsm");
        assert_eq!(format_of(Path::new("C:\\a\\B.XLSM")), Some(SpreadsheetFormat::Xlsm));
        assert_eq!(format_of(Path::new("C:\\a\\B.xls")), None);
    }

    /// Native-only: writes files. A save replaces the file and leaves nothing beside it.
    #[test]
    fn a_save_replaces_the_file_and_leaves_nothing_beside_it() {
        let folder = std::env::temp_dir().join(format!("dnacalc-files-{}", std::process::id()));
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

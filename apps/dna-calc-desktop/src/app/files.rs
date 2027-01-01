//! The workbook's file in DNA Calc's window: Save, Save As and Open, asked by Classic's page
//! (`desktop:file.save`, `desktop:file.save-as`, `desktop:file.open`) and by closing the window
//! (dc-dac89, dc-7e5b6). The program shows its own dialogs and writes the file itself, so a saved
//! workbook goes back to the file it came from, as in Excel.
use super::App;
use calc_host::SpreadsheetFormat;
use calc_platform_desktop::write_replacing;
use calc_platform_desktop::dialogs::{self, Buttons, FileFilter, FileQuestion, FileUse, Pressed};
use std::path::{Path, PathBuf};

/// The title the program's messages carry.
pub(super) const TITLE: &str = calc_identity::THIS.name;

/// The workbook on show, as Save sees it.
#[derive(Clone)]
pub(super) struct ShownFile {
    /// The workbook's name, as Excel shows it (`Book1`, `Sales.xlsx`).
    pub(super) title: String,
    /// The file it was opened from or last saved to, when the program knows it.
    pub(super) location: Option<PathBuf>,
    /// The format Save writes.
    pub(super) format: SpreadsheetFormat,
    /// Whether it has a VBA project.
    pub(super) macros: bool,
    /// Whether it changed since it was opened or last saved.
    pub(super) unsaved: bool,
}

impl From<calc_skin_host::WorkbookFile> for ShownFile {
    fn from(file: calc_skin_host::WorkbookFile) -> Self {
        Self {
            title: file.name,
            location: file.location.map(PathBuf::from),
            format: file.format,
            macros: file.macros,
            unsaved: file.unsaved,
        }
    }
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

/// Where a save goes, and how.
#[derive(Debug, PartialEq, Eq)]
struct SavePlace {
    path: PathBuf,
    format: SpreadsheetFormat,
    /// The person agreed that the file leaves the workbook's macros out.
    drop_macros: bool,
}

/// Asks `place` for the file until its type can hold the macros of `file`, or the person says (`drops`) that they may
/// be left out. After a No the dialog comes again and offers the type with macros, as Excel advises.
fn choose_place(
    mut file: ShownFile,
    mut save_as: bool,
    mut place: impl FnMut(&ShownFile, bool) -> Result<Option<PathBuf>, String>,
    mut drops: impl FnMut(&Path) -> bool,
) -> Result<Option<SavePlace>, String> {
    loop {
        let Some(path) = place(&file, save_as)? else { return Ok(None) };
        let format = format_of(&path).unwrap_or(file.format);
        let loses = file.macros && !format.macro_enabled();
        if !loses || drops(&path) {
            return Ok(Some(SavePlace { path, format, drop_macros: loses }));
        }
        file.format = if format.is_template() { SpreadsheetFormat::Xltm } else { SpreadsheetFormat::Xlsm };
        save_as = true;
    }
}

/// The workbook a dialog-free step could not read: a calculation, a macro or an add-in holds it and
/// pumps messages meanwhile.
pub(super) fn busy() -> String {
    "DNA Calc is busy: a calculation or a macro is still running".to_owned()
}

impl App {
    /// A command Classic's page asked of the program (`desktop:<command>`).
    pub(super) fn desktop_command(&self, command: &str) {
        // The page tells its colors: the next start begins with them.
        if let Some(colors) = command.strip_prefix("look-at-start:") {
            if let Err(why) = calc_platform_desktop::StartLook::remember(&calc_platform_desktop::folders::page_data(), colors) {
                eprintln!("dna-calc-desktop: the next start has other colors: {why}");
            }
            return;
        }
        if let Some(tall) = command.strip_prefix("pane-room:") {
            self.heard_pane_room(tall);
            return;
        }
        let done = match command {
            // The page has its files and prepares itself: time for the workbook it is going to ask for.
            "prepare" => {
                self.prepare_startup_workbook();
                Ok(())
            }
            command if command.starts_with("update.") => self.update_command(&command[7..]),
            command if command.starts_with("workshop.") => self.workshop_command(&command[9..]),
            "file.open" => self.open_command(),
            "file.save" => self.save_shown(false).map(drop),
            "file.save-as" => self.save_shown(true).map(drop),
            // Close: the workbook on show, and with the last one the window. A changed workbook is asked about as ever.
            "window.close" if self.own_windows.is_none() && self.with_shown_host(|host| host.other_files().len()).unwrap_or_default() > 0 => {
                self.close_shown(true)
            }
            "window.close" => {
                if self.may_close() && self.leave(&self.window()) == super::closing::CloseAnswer::Ends {
                    self.quit.set(true);
                }
                Ok(())
            }
            "recovery.settled" => {
                if let Some(Err(why)) = self.window().journal.as_ref().map(|journal| journal.settled()) {
                    eprintln!("dna-calc-desktop: this window comes back once more after a failure: {why}");
                }
                Ok(())
            }
            "recovery.restored" => {
                self.with_shown_host(|host| host.recovered_unsaved());
                Ok(())
            }
            "macros.edit" => self.edit_macros_command(),
            "macros.debug" => self.debug_macros_command(),
            other => Err(format!("DNA Calc has no command {other:?}")),
        };
        if let Err(why) = done {
            self.tell(&why);
        }
    }

    /// The workbook on show: Classic's when its page is connected, else the provisional workbook a
    /// COM client works on. `None` while it is busy.
    pub(super) fn shown_file(&self) -> Option<ShownFile> {
        self.with_shown_host(|host| host.file()).flatten().map(ShownFile::from)
    }

    /// Save (`save_as` false: to the file the workbook came from, asking where only when it has
    /// none) or Save As. `Ok(false)` when the person cancelled the dialog or a `BeforeSave` handler
    /// cancelled the save.
    pub(super) fn save_shown(&self, save_as: bool) -> Result<bool, String> {
        let file = self.shown_file().ok_or_else(busy)?;
        match self.place_for(&file, save_as)? {
            Some(place) => self.write_shown(&place),
            None => Ok(false),
        }
    }

    fn place_for(&self, file: &ShownFile, save_as: bool) -> Result<Option<SavePlace>, String> {
        choose_place(file.clone(), save_as, |file, save_as| self.ask_where(file, save_as), |path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let _others = self.asking();
            dialogs::message(
                self.window().frame,
                TITLE,
                &format!(
                    "'{name}' is a macro-free workbook. The macros of this workbook can't be saved in it.\n\n\
                     To keep them, click No and choose a macro-enabled file type. To save without the macros, click Yes."
                ),
                Buttons::NoYes,
                false,
            ) == Pressed::Yes
        })
    }

    /// The file to save to: the workbook's own, or (`save_as`, or when it has none of its format) the one the person
    /// names. `None` when they cancelled the dialog.
    fn ask_where(&self, file: &ShownFile, save_as: bool) -> Result<Option<PathBuf>, String> {
        if let Some(path) = (!save_as).then(|| file.saved_in_place()).flatten() {
            return Ok(Some(path));
        }
        if let Some(folder) = &self.options.save_dir {
            // The browsers' name for a copy, which the test cases open again.
            // An offered name can have the workbook's folder.
            let offered = PathBuf::from(file.offered_name());
            let stem = offered.file_stem().unwrap_or_default().to_string_lossy();
            return Ok(Some(folder.join(format!("{stem} (copy).{}", file.format.extension()))));
        }
        // The workbook's own format first; either workbook format may be chosen.
        let mut filters = vec![save_filter(file.format)];
        for other in [SpreadsheetFormat::Xlsx, SpreadsheetFormat::Xlsm] {
            if other != file.format {
                filters.push(save_filter(other));
            }
        }
        let _others = self.asking();
        dialogs::save_file_named(self.window().frame, "Save As", &filters, &file.offered_name(), file.format.extension())
    }

    /// Save of a workbook that is open beside the one on show, for the person who closes the program. `Ok(false)` when
    /// they or a `BeforeSave` handler cancelled.
    pub(super) fn save_other(&self, id: u64, file: &ShownFile) -> Result<bool, String> {
        let Some(SavePlace { path, format, drop_macros }) = self.place_for(file, false)? else { return Ok(false) };
        self.with_shown_host(|host| {
            host.save_other_as(id, &path.to_string_lossy(), format, drop_macros, |bytes| write_replacing(&path, bytes))
        })
        .ok_or_else(busy)?
    }

    /// Writes the workbook on show to `place`; it then has that name and place.
    fn write_shown(&self, place: &SavePlace) -> Result<bool, String> {
        let SavePlace { path, format, drop_macros } = place;
        let full_name = path.to_string_lossy().into_owned();
        let saved = self
            .with_shown_host(|host| {
                host.file().ok_or_else(busy)?;
                let write = |bytes: &[u8]| write_replacing(path, bytes);
                if *drop_macros { host.save_without_macros(&full_name, *format, write) } else { host.save_as(&full_name, *format, write) }
            })
            .ok_or_else(busy)?;
        // Its name and folder changed: the object model and the COM registration follow.
        if saved == Ok(true) {
            self.com.workbook_renamed();
            self.sync_classic_automation();
            self.publish_workbook();
        }
        saved
    }

    /// Open: the program's dialog, then the page opens the chosen workbook beside the others, and the program records
    /// where its file is.
    fn open_command(&self) -> Result<(), String> {
        if self.options.save_dir.is_some() {
            return Err("Open asks nobody in a run of the test cases".into());
        }
        let _others = self.asking();
        let Some(path) = dialogs::open_file(
            self.window().frame,
            "Open",
            &[FileFilter {
                name: "Excel workbooks",
                patterns: "*.xlsx;*.xlsm;*.xlsb;*.xltx;*.xltm;*.xls",
            }],
        )?
        else {
            return Ok(());
        };
        self.open_path(&path)
    }

    /// Has the page open the file at `path`, as Open does once the person chose it.
    fn open_path(&self, path: &Path) -> Result<(), String> {
        let path = calc_host_vba::macro_files::whole_name(path.to_owned());
        let opened = super::read_open_file(&path)?;
        let window = self.window();
        let skin = window.skin.try_borrow().map_err(|_| busy())?;
        let primary = skin.primary().ok_or_else(busy)?;
        primary.host().stage_desktop_file(
            opened.name.clone(), path.to_string_lossy().into_owned(), opened.bytes.clone(), opened.origin,
        );
        drop(skin);
        self.post(&format!("desktop:open:{}", opened.name), Some(&opened.bytes));
        Ok(())
    }

    /// Shows the file dialog that a macro waits for (`GetOpenFilename`, `GetSaveAsFilename`, `FileDialog`), and gives the
    /// macro the paths. Once per tick, because the dialog runs its own message loop and the workbook must be free.
    pub(super) fn serve_macro_files(&self) {
        for window in self.open_windows() {
            let _for = self.serving(&window);
            let Some(wanted) = self.with_shown_host(|host| host.wanted_files()).flatten() else { continue };
            let chosen = if self.options.save_dir.is_some() {
                Ok(Vec::new())
            } else {
                let _others = self.asking();
                ask_for_macro(window.frame, &wanted)
            };
            let chosen = chosen.unwrap_or_else(|why| {
                self.tell(&why);
                Vec::new()
            });
            let paths = chosen.into_iter().map(|path| calc_host_vba::macro_files::whole_name(path).to_string_lossy().into_owned()).collect::<Vec<_>>();
            // The dialog's message loop is over, so nothing holds the workbook.
            self.with_shown_host(|host| host.choose_files((!paths.is_empty()).then_some(paths)));
            self.post_primary_packets();
        }
    }

    /// What Finder and the menu bar asked for. A file that comes before the page has its workbook is the one the program
    /// starts with, as `--open` names it; anything else waits for the page.
    #[cfg(target_os = "macos")]
    pub(super) fn do_what_was_asked(&self) {
        use calc_platform_desktop::Asked;
        for asked in calc_platform_desktop::take_asked() {
            match asked {
                // At once, and not after what waits for a page: it may be the page that does not come.
                Asked::Quit => {
                    if self.quit_all(true) {
                        self.quit.set(true);
                    }
                }
                other => self.asked.borrow_mut().push_back(other),
            }
        }
        let connected = self.window().skin.try_borrow().is_ok_and(|skin| skin.has_primary());
        if !connected {
            // Once the first workbook is read, or in a further window, the file waits and opens beside the others.
            if self.provisional.borrow().is_none() || self.prepared.borrow().is_some() {
                return;
            }
            let mut asked = self.asked.borrow_mut();
            let mut opening = self.opening.borrow_mut();
            if opening.is_none() && let Some(at) = asked.iter().position(|asked| matches!(asked, Asked::Open(_)))
                && let Some(Asked::Open(path)) = asked.remove(at)
            {
                match super::read_open_file(&path) {
                    Ok(file) => *opening = Some(file),
                    Err(why) => {
                        drop((asked, opening));
                        self.tell(&why);
                    }
                }
            }
            return;
        }
        // One at a time: each may ask the person something.
        let next = self.asked.borrow_mut().pop_front();
        match next {
            Some(Asked::Open(path)) => {
                if let Err(why) = self.open_path(&path) {
                    self.tell(&why);
                }
            }
            Some(Asked::Command(command)) => self.post(&format!("desktop:run:{command}"), None),
            Some(Asked::Quit) | None => {}
        }
    }

    /// Tells the person something went wrong.
    pub(super) fn tell(&self, why: &str) {
        if self.options.save_dir.is_some() {
            eprintln!("dna-calc-desktop: {why}");
            return;
        }
        let _others = self.asking();
        dialogs::message(self.window().frame, TITLE, why, Buttons::Ok, true);
    }
}

/// The program's dialog for what a macro asks.
fn ask_for_macro(frame: *mut std::ffi::c_void, wanted: &calc_object_model::FileDialog) -> Result<Vec<PathBuf>, String> {
    let patterns: Vec<_> = wanted.types.iter().map(|kind| kind.patterns.join(";")).collect();
    let filters: Vec<_> =
        wanted.types.iter().zip(&patterns).map(|(kind, patterns)| FileFilter { name: &kind.label, patterns }).collect();
    let (usage, title) = match wanted {
        wanted if wanted.folder => (FileUse::Folder, "Browse"),
        wanted if wanted.save => (FileUse::Save, "Save As"),
        wanted if wanted.multi_select => (FileUse::OpenSeveral, "Open"),
        _ => (FileUse::Open, "Open"),
    };
    dialogs::ask_for_files(frame, &FileQuestion {
        usage,
        title: wanted.title.as_deref().unwrap_or(title),
        filters: &filters,
        filter: wanted.type_index.max(1) as usize - 1,
        place: wanted.suggested.as_deref().unwrap_or_default(),
    })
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

#[cfg(test)]
mod tests {
    use super::{SavePlace, ShownFile, choose_place, format_of};
    use calc_platform_desktop::write_replacing;
    use calc_host::SpreadsheetFormat;
    use std::path::{Path, PathBuf};

    fn shown(title: &str, location: Option<&str>, format: SpreadsheetFormat) -> ShownFile {
        ShownFile {
            title: title.to_owned(),
            location: location.map(PathBuf::from),
            format,
            macros: false,
            unsaved: true,
        }
    }

    /// Native-only: the desktop program's Save. It writes to the file the workbook came from only
    /// when that file has the format Save writes, and Save As offers the name in the file's folder.
    #[test]
    fn save_writes_the_file_it_came_from_only_in_its_own_format() {
        let (ours, theirs) = if cfg!(windows) {
            ("C:\\Work\\Sales.xlsx", "C:\\Work\\Sales.xlsb")
        } else {
            ("/home/sam/Sales.xlsx", "/home/sam/Sales.xlsb")
        };
        let opened = shown("Sales.xlsx", Some(ours), SpreadsheetFormat::Xlsx);
        assert_eq!(opened.saved_in_place().as_deref(), Some(Path::new(ours)));
        let binary = shown("Sales.xlsb", Some(theirs), SpreadsheetFormat::Xlsx);
        assert!(binary.saved_in_place().is_none(), "an .xlsb is saved as a new .xlsx, never over itself");
        assert_eq!(binary.offered_name(), ours);
        let new = shown("Book1", None, SpreadsheetFormat::Xlsm);
        assert!(new.saved_in_place().is_none());
        assert_eq!(new.offered_name(), "Book1.xlsm");
        assert_eq!(format_of(Path::new("C:\\a\\B.XLSM")), Some(SpreadsheetFormat::Xlsm));
        assert_eq!(format_of(Path::new("C:\\a\\B.xls")), None);
    }

    /// Native-only: the desktop program's Save. A workbook with macros goes into a file without them only when the
    /// person agrees; a No brings the dialog back with the type that keeps them.
    #[test]
    fn dc_0wff5__a_save_without_macros_is_asked_about() {
        use SpreadsheetFormat::{Xlsm, Xlsx};
        let mut file = shown("Sales.xlsm", Some("/w/Sales.xlsm"), Xlsm);
        let run = |file: &ShownFile, save_as: bool, chosen: &[Option<&str>], agrees: bool| {
            let (mut offered, mut asked, mut chosen) = (Vec::new(), 0, chosen.iter());
            let place = choose_place(file.clone(), save_as, |file, save_as| {
                offered.push((file.format, save_as));
                Ok(chosen.next().expect("no more questions").map(PathBuf::from))
            }, |_| { asked += 1; agrees }).unwrap();
            (place, offered, asked)
        };
        let to = |path: &str, format, drop_macros| Some(SavePlace { path: path.into(), format, drop_macros });
        assert_eq!(run(&file, true, &[Some("/w/a.xlsx")], false), (to("/w/a.xlsx", Xlsx, false), vec![(Xlsm, true)], 0), "it has no macros");
        file.macros = true;
        assert_eq!(run(&file, false, &[Some("/w/Sales.xlsm")], false), (to("/w/Sales.xlsm", Xlsm, false), vec![(Xlsm, false)], 0));
        assert_eq!(run(&file, true, &[Some("/w/a.xlsx")], true), (to("/w/a.xlsx", Xlsx, true), vec![(Xlsm, true)], 1));
        file.format = Xlsx;
        let back = run(&file, false, &[Some("/w/a.xlsx"), Some("/w/a.xlsm")], false);
        assert_eq!(back, (to("/w/a.xlsm", Xlsm, false), vec![(Xlsx, false), (Xlsm, true)], 1));
        assert_eq!(run(&file, false, &[Some("/w/a.xlsx"), None], false).0, None);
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

//! The file dialogs and message boxes, GTK's. They block the calling thread until the person answers, as Windows' do,
//! so an application opens one from a command it handles, never from a pump.
use super::shell::window_of;
pub use crate::dialog_choices::{Buttons, FileFilter, FileQuestion, FileUse, Pressed};
use crate::dialog_choices::labelled;
use gtk::{ButtonsType, FileChooserAction, MessageType, ResponseType, prelude::*};
use std::{
    cell::RefCell,
    ffi::c_void,
    path::{Path, PathBuf},
};

thread_local! {
    /// The folder of the file chosen last, where the next dialog starts.
    static FOLDER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// The file the person chooses to open, or `None` when they cancel.
pub fn open_file(owner: *mut c_void, title: &str, filters: &[FileFilter<'_>]) -> Result<Option<PathBuf>, String> {
    let dialog = labelled(filters, |filters| chooser(owner, title, filters, FileChooserAction::Open, "_Open"));
    let chosen = ask(&dialog);
    close(&dialog);
    Ok(chosen)
}

/// The file the person chooses to save as (asking before it replaces one), or `None` when they cancel.
pub fn save_file(
    owner: *mut c_void, title: &str, filters: &[FileFilter<'_>], extension: &str,
) -> Result<Option<PathBuf>, String> {
    save_file_named(owner, title, filters, "", extension)
}

/// As [`save_file`], with `name` offered as the file's name; a full path also opens the dialog in its folder. A name
/// typed without an extension gets that of the chosen file type, or else `extension`.
pub fn save_file_named(
    owner: *mut c_void, title: &str, filters: &[FileFilter<'_>], name: &str, extension: &str,
) -> Result<Option<PathBuf>, String> {
    let dialog = labelled(filters, |filters| chooser(owner, title, filters, FileChooserAction::Save, "_Save"));
    let chosen = save_in(&dialog, name, extension);
    close(&dialog);
    chosen
}

/// GTK keeps every window until it is destroyed.
fn close(dialog: &gtk::FileChooserDialog) {
    // SAFETY: nothing uses the dialog after this.
    unsafe { dialog.destroy() };
}

fn save_in(dialog: &gtk::FileChooserDialog, name: &str, extension: &str) -> Result<Option<PathBuf>, String> {
    let name = Path::new(name);
    if let Some(folder) = name.parent().filter(|folder| folder.is_dir()) {
        dialog.set_current_folder(folder);
    }
    if let Some(name) = name.file_name() {
        dialog.set_current_name(&name.to_string_lossy());
    }
    // Another file type changes the name's extension.
    dialog.connect_filter_notify(|dialog| {
        if let (Some(name), Some(extension)) = (dialog.current_name(), chosen_extension(dialog)) {
            dialog.set_current_name(&Path::new(name.as_str()).with_extension(extension).to_string_lossy());
        }
    });
    loop {
        let Some(path) = ask(dialog) else { return Ok(None) };
        let path = with_extension(path, &chosen_extension(dialog).unwrap_or_else(|| extension.to_owned()));
        if !path.exists() || replaces(dialog, &path) {
            return Ok(Some(path));
        }
        dialog.show();
    }
}

/// What the person chooses for `question`: nothing when they cancel.
pub fn ask_for_files(owner: *mut c_void, question: &FileQuestion<'_>) -> Result<Vec<PathBuf>, String> {
    let FileQuestion { usage, title, filters, filter, .. } = *question;
    let (action, accept) = match usage {
        FileUse::Open | FileUse::OpenSeveral => (FileChooserAction::Open, "_Open"),
        FileUse::Save => (FileChooserAction::Save, "_Save"),
        FileUse::Folder => (FileChooserAction::SelectFolder, "_Select"),
    };
    let dialog = chooser(owner, title, filters, action, accept);
    if let Some(first) = dialog.list_filters().get(filter) {
        dialog.set_filter(first);
    }
    let (folder, name) = question.start();
    if let Some(folder) = folder {
        dialog.set_current_folder(folder);
    }
    if usage == FileUse::Save {
        return Ok(save_in(&dialog, name, question.extension())?.into_iter().collect());
    }
    dialog.set_select_multiple(usage == FileUse::OpenSeveral);
    let Some(first) = ask(&dialog) else { return Ok(Vec::new()) };
    if usage == FileUse::OpenSeveral { Ok(dialog.filenames()) } else { Ok(vec![first]) }
}

fn with_extension(path: PathBuf, extension: &str) -> PathBuf {
    if path.extension().is_some() || extension.is_empty() { path } else { path.with_extension(extension) }
}

fn chooser(
    owner: *mut c_void, title: &str, filters: &[FileFilter<'_>], action: FileChooserAction, accept: &str,
) -> gtk::FileChooserDialog {
    let owner = window_of(owner as usize);
    let dialog = gtk::FileChooserDialog::new(Some(title), owner.as_ref(), action);
    dialog.add_buttons(&[("_Cancel", ResponseType::Cancel), (accept, ResponseType::Accept)]);
    dialog.set_default_response(ResponseType::Accept);
    dialog.set_modal(true);
    for filter in filters {
        let shown = gtk::FileFilter::new();
        shown.set_name(Some(filter.name));
        for pattern in patterns(filter.patterns) {
            shown.add_pattern(&pattern);
        }
        dialog.add_filter(shown);
    }
    let documents = || gtk::glib::user_special_dir(gtk::glib::UserDirectory::Documents);
    if let Some(folder) = FOLDER.with_borrow(Clone::clone).or_else(documents).filter(|folder| folder.is_dir()) {
        dialog.set_current_folder(folder);
    }
    dialog
}

/// The patterns of a filter as GTK reads them: `*.xlsx;*.xls` in either case, and `*.*`, which names every file on
/// Windows only.
fn patterns(list: &str) -> Vec<String> {
    list.split(';')
        .map(|pattern| match pattern {
            "*.*" => "*".to_owned(),
            pattern => pattern
                .chars()
                .map(|c| match c.is_ascii_alphabetic() {
                    true => format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase()),
                    false => c.to_string(),
                })
                .collect(),
        })
        .collect()
}

/// The extension that the chosen file type writes; its name ends in it: `Excel Workbook (*.xlsx)`.
fn chosen_extension(dialog: &gtk::FileChooserDialog) -> Option<String> {
    let name = dialog.filter()?.name()?;
    let extension = name.strip_suffix(')')?.rsplit_once("(*.")?.1;
    Some(extension.to_owned())
}

fn ask(dialog: &gtk::FileChooserDialog) -> Option<PathBuf> {
    let answer = dialog.run();
    let path = (answer == ResponseType::Accept).then(|| dialog.filename()).flatten();
    if let Some(folder) = path.as_ref().and_then(|path| path.parent()) {
        FOLDER.set(Some(folder.to_owned()));
    }
    dialog.hide();
    path
}

fn replaces(owner: &gtk::FileChooserDialog, path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let question = format!("{name} already exists.\nDo you want to replace it?");
    boxed(Some(owner.upcast_ref()), "Confirm Save As", &question, Buttons::YesNo, false) == Pressed::Yes
}

/// A message box over `owner` (none when null), which blocks until the person answers. Closing the box counts as Cancel
/// (or No when there is no Cancel).
pub fn message(owner: *mut c_void, title: &str, text: &str, buttons: Buttons, warning: bool) -> Pressed {
    // One that comes before the first window, such as a refusal to start.
    if gtk::init().is_err() {
        eprintln!("{title}: {text}");
        return if buttons == Buttons::Ok { Pressed::Ok } else { Pressed::Cancel };
    }
    boxed(window_of(owner as usize).as_ref(), title, text, buttons, warning)
}

fn boxed(owner: Option<&gtk::Window>, title: &str, text: &str, buttons: Buttons, warning: bool) -> Pressed {
    let kind = match (warning, buttons) {
        (true, _) => MessageType::Error,
        (false, Buttons::NoYes | Buttons::SaveDontSaveCancel) => MessageType::Warning,
        (false, Buttons::Ok) => MessageType::Info,
        (false, _) => MessageType::Question,
    };
    let dialog = gtk::MessageDialog::new(owner, gtk::DialogFlags::MODAL, kind, ButtonsType::None, text);
    dialog.set_title(title);
    let (yes, no, cancel) = (ResponseType::Yes, ResponseType::No, ResponseType::Cancel);
    let (choices, default): (&[_], _) = match buttons {
        Buttons::Ok => (&[("_OK", ResponseType::Ok)], ResponseType::Ok),
        Buttons::OkCancel => (&[("_Cancel", cancel), ("_OK", ResponseType::Ok)], ResponseType::Ok),
        Buttons::YesNo => (&[("_No", no), ("_Yes", yes)], yes),
        Buttons::NoYes => (&[("_Yes", yes), ("_No", no)], no),
        Buttons::YesNoCancel => (&[("_Cancel", cancel), ("_No", no), ("_Yes", yes)], yes),
        Buttons::SaveDontSaveCancel => (&[("Do_n't Save", no), ("_Cancel", cancel), ("_Save", yes)], yes),
    };
    dialog.add_buttons(choices);
    dialog.set_default_response(default);
    let answer = dialog.run();
    // SAFETY: the box is this function's own.
    unsafe { dialog.destroy() };
    match answer {
        ResponseType::Yes => Pressed::Yes,
        ResponseType::No => Pressed::No,
        ResponseType::Ok => Pressed::Ok,
        _ => match buttons {
            Buttons::Ok => Pressed::Ok,
            Buttons::YesNo | Buttons::NoYes => Pressed::No,
            _ => Pressed::Cancel,
        },
    }
}

/// Opens `url` in the person's default program for it.
pub fn open_url(url: &str) {
    if !crate::page_origin::is_web_address(url) {
        eprintln!("dna-calc: {url:?} is no web address");
        return;
    }
    open(url);
}

/// Shows a folder in the desktop's file manager.
pub fn show_folder(folder: &Path) {
    if folder.is_dir() {
        open(&crate::folder_address(folder));
    }
}

fn open(url: &str) {
    if let Err(why) = gtk::gio::AppInfo::launch_default_for_uri(url, None::<&gtk::gio::AppLaunchContext>) {
        eprintln!("dna-calc: cannot open {url}: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_finds_a_name_in_either_case() {
        assert_eq!(patterns("*.xls;*.*"), ["*.[xX][lL][sS]", "*"]);
        assert_eq!(with_extension("/a/Book1".into(), "xlsx"), Path::new("/a/Book1.xlsx"));
        assert_eq!(with_extension("/a/Book1.xlsm".into(), "xlsx"), Path::new("/a/Book1.xlsm"));
    }
}

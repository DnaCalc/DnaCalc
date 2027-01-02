//! The file dialogs and message boxes, AppKit's. They block the calling thread until the person answers, as Windows'
//! do, so an application opens one from a command it handles, never from a pump.
use super::{main_thread, shell::{Window, window_of}};
pub use crate::dialog_choices::{Buttons, FileFilter, FileQuestion, FileUse, Pressed};
use block2::{DynBlock, RcBlock};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSAlertStyle, NSApplication, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSSavePanel, NSWindow, NSWorkspace,
};
use objc2_foundation::{NSArray, NSString, NSURL};
use objc2_uniform_type_identifiers::UTType;
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
};

/// The file the person chooses to open, or `None` when they cancel.
pub fn open_file(_owner: *mut c_void, title: &str, filters: &[FileFilter<'_>]) -> Result<Option<PathBuf>, String> {
    let panel = NSOpenPanel::openPanel(main_thread());
    panel.setAllowsMultipleSelection(false);
    allow(&panel, title, filters);
    Ok(ask(&panel))
}

/// The file the person chooses to save as (asking before it replaces one), or `None` when they cancel.
pub fn save_file(
    owner: *mut c_void, title: &str, filters: &[FileFilter<'_>], extension: &str,
) -> Result<Option<PathBuf>, String> {
    save_file_named(owner, title, filters, "", extension)
}

/// As [`save_file`], with `name` offered as the file's name; a full path also opens the dialog in its folder. The
/// panel adds the extension of an allowed type to a name without one, and lets the person choose another by typing it.
pub fn save_file_named(
    owner: *mut c_void, title: &str, filters: &[FileFilter<'_>], name: &str, _extension: &str,
) -> Result<Option<PathBuf>, String> {
    let panel = NSSavePanel::savePanel(main_thread());
    allow(&panel, title, filters);
    panel.setExtensionHidden(false);
    let name = Path::new(name);
    if let Some(folder) = name.parent().filter(|folder| folder.is_dir()) {
        let folder = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&folder.to_string_lossy()), true);
        panel.setDirectoryURL(Some(&folder));
    }
    if let Some(name) = name.file_name() {
        panel.setNameFieldStringValue(&NSString::from_str(&name.to_string_lossy()));
    }
    let answer = match under(owner) {
        Some(window) => wait_on(&window, &panel, |answered| panel.beginSheetModalForWindow_completionHandler(&window, answered)),
        None => panel.runModal(),
    };
    Ok((answer == NSModalResponseOK).then(|| super::path_of(&*panel.URL()?)).flatten())
}

/// What the person chooses for `question`: nothing when they cancel.
pub fn ask_for_files(owner: *mut c_void, question: &FileQuestion<'_>) -> Result<Vec<PathBuf>, String> {
    let FileQuestion { usage, title, filters, place, .. } = *question;
    if usage == FileUse::Save {
        return Ok(save_file_named(owner, title, filters, place, question.extension())?.into_iter().collect());
    }
    let panel = NSOpenPanel::openPanel(main_thread());
    panel.setAllowsMultipleSelection(usage == FileUse::OpenSeveral);
    panel.setCanChooseDirectories(usage == FileUse::Folder);
    panel.setCanChooseFiles(usage != FileUse::Folder);
    if usage == FileUse::Folder {
        panel.setMessage(Some(&NSString::from_str(title)));
    } else {
        allow(&panel, title, filters);
    }
    if let (Some(folder), _) = question.start() {
        let folder = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&folder.to_string_lossy()), true);
        panel.setDirectoryURL(Some(&folder));
    }
    if ask(&panel).is_none() {
        return Ok(Vec::new());
    }
    Ok(panel.URLs().iter().filter_map(|url| super::path_of(&url)).collect())
}

/// A filter that names every file allows every type.
fn allow(panel: &NSSavePanel, title: &str, filters: &[FileFilter<'_>]) {
    panel.setMessage(Some(&NSString::from_str(title)));
    let patterns = || filters.iter().flat_map(|filter| filter.patterns.split(';'));
    if patterns().any(|pattern| pattern == "*.*") {
        return;
    }
    let types: Vec<_> = patterns()
        .filter_map(|pattern| UTType::typeWithFilenameExtension(&NSString::from_str(pattern.strip_prefix("*.")?)))
        .collect();
    panel.setAllowedContentTypes(&NSArray::from_retained_slice(&types));
}

fn ask(panel: &NSSavePanel) -> Option<PathBuf> {
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    super::path_of(&*panel.URL()?)
}

/// The window that a question about it slides out of: it shows, and no other question hangs on it.
fn under(owner: *mut c_void) -> Option<Window> {
    window_of(owner as usize).filter(|window| window.isVisible() && !window.isMiniaturized() && window.attachedSheet().is_none())
}

/// Shows `sheet` on `window` with `begin`, and waits for the answer. Meanwhile no window of the program takes anything.
fn wait_on(window: &NSWindow, sheet: &NSWindow, begin: impl FnOnce(&DynBlock<dyn Fn(NSModalResponse)>)) -> NSModalResponse {
    window.makeKeyAndOrderFront(None);
    let app = NSApplication::sharedApplication(main_thread());
    let answered = RcBlock::new(|answer: NSModalResponse| NSApplication::sharedApplication(main_thread()).stopModalWithCode(answer));
    begin(&answered);
    app.runModalForWindow(sheet)
}

/// A message box, which blocks until the person answers. It hangs on the window `owner` where that shows.
pub fn message(owner: *mut c_void, title: &str, text: &str, buttons: Buttons, warning: bool) -> Pressed {
    let alert = NSAlert::new(main_thread());
    let (first, rest) = text.split_once("\n\n").unwrap_or((text, ""));
    alert.setMessageText(&NSString::from_str(first));
    alert.setInformativeText(&NSString::from_str(rest));
    alert.window().setTitle(&NSString::from_str(title));
    alert.setAlertStyle(if warning { NSAlertStyle::Critical } else { NSAlertStyle::Warning });
    // The first button is the one that Return presses. The system gives one that says Cancel the Escape key.
    let choices: &[(&str, Pressed)] = match buttons {
        Buttons::Ok => &[("OK", Pressed::Ok)],
        Buttons::OkCancel => &[("OK", Pressed::Ok), ("Cancel", Pressed::Cancel)],
        Buttons::YesNo => &[("Yes", Pressed::Yes), ("No", Pressed::No)],
        Buttons::NoYes => &[("No", Pressed::No), ("Yes", Pressed::Yes)],
        Buttons::YesNoCancel => &[("Yes", Pressed::Yes), ("Cancel", Pressed::Cancel), ("No", Pressed::No)],
        Buttons::SaveDontSaveCancel => {
            &[("Save", Pressed::Yes), ("Cancel", Pressed::Cancel), ("Don\u{2019}t Save", Pressed::No)]
        }
    };
    for (label, _) in choices {
        alert.addButtonWithTitle(&NSString::from_str(label));
    }
    let answer = match under(owner) {
        Some(window) => wait_on(&window, &alert.window(), |answered| alert.beginSheetModalForWindow_completionHandler(&window, Some(answered))),
        None => alert.runModal(),
    };
    let at = if answer == NSAlertFirstButtonReturn { 0 } else if answer == NSAlertSecondButtonReturn { 1 } else { 2 };
    choices.get(at).or(choices.last()).expect("a box has a button").1
}

/// Opens `url` in the person's default program for it.
pub fn open_url(url: &str) {
    if !crate::page_origin::is_web_address(url) {
        eprintln!("dna-calc: {url:?} is no web address");
        return;
    }
    open(url);
}

/// Shows a folder in the Finder.
pub fn show_folder(folder: &Path) {
    if folder.is_dir() {
        open(&crate::folder_address(folder));
    }
}

fn open(url: &str) {
    let opened = NSURL::URLWithString(&NSString::from_str(url)).is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url));
    if !opened {
        eprintln!("dna-calc: cannot open {url}");
    }
}

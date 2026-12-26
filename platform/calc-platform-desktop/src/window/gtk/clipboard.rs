//! The text on the desktop's clipboard, for a macro's `MSForms.DataObject`. A page has its own way to the clipboard.

fn clipboard() -> Option<gtk::Clipboard> {
    gtk::is_initialized_main_thread().then(|| gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD))
}

/// The text on the clipboard, if it has one.
pub fn text() -> Option<String> {
    clipboard()?.wait_for_text().map(Into::into)
}

/// Puts `text` on the clipboard in place of all that is there.
pub fn set_text(text: &str) -> Result<(), String> {
    clipboard().ok_or("the program has no window")?.set_text(text);
    Ok(())
}

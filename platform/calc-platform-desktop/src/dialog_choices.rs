//! What a dialog offers and what the person chose, the same on every platform.

/// One entry of a dialog's file type list: a name and the patterns it shows (`*.xll;*.xlam`).
#[derive(Clone, Copy, Debug)]
pub struct FileFilter<'a> {
    pub name: &'a str,
    pub patterns: &'a str,
}

/// What a `message` box offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    Ok,
    OkCancel,
    YesNo,
    YesNoCancel,
    /// Yes, No and Cancel, labelled Save, Don't Save and Cancel, as Excel asks before closing a
    /// changed workbook. Save answers [`Pressed::Yes`] and Don't Save [`Pressed::No`].
    SaveDontSaveCancel,
}

/// What the person pressed in a `message` box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    Ok,
    Yes,
    No,
    Cancel,
}

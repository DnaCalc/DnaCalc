//! What a dialog offers and what the person chose, the same on every platform.
use std::path::Path;

/// One entry of a dialog's file type list: a name and the patterns it shows (`*.xll;*.xlam`).
#[derive(Clone, Copy, Debug)]
pub struct FileFilter<'a> {
    pub name: &'a str,
    pub patterns: &'a str,
}

impl FileFilter<'_> {
    /// The name with the patterns behind it, `Add-ins (*.xll; *.xlam)`: what the list of our own dialogs shows, so that the
    /// person sees which files it looks for. A macro's filter has the name that the macro gives it.
    pub(crate) fn label(&self) -> String {
        if self.name.contains("*.") { self.name.to_owned() } else { format!("{} ({})", self.name, self.patterns.replace(';', "; ")) }
    }
}

/// The filters of one of our own dialogs with their [`FileFilter::label`]s, as `with` reads them.
pub(crate) fn labelled<T>(filters: &[FileFilter<'_>], with: impl FnOnce(&[FileFilter<'_>]) -> T) -> T {
    let labels: Vec<String> = filters.iter().map(FileFilter::label).collect();
    let filters: Vec<_> = labels.iter().zip(filters).map(|(name, filter)| FileFilter { name, patterns: filter.patterns }).collect();
    with(&filters)
}

/// What [`FileQuestion`] asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileUse {
    /// One file that exists.
    Open,
    /// One file or more that exist.
    OpenSeveral,
    /// A file to write. The dialog asks before it replaces one.
    Save,
    /// A folder.
    Folder,
}

/// A file dialog that a macro asks for.
#[derive(Clone, Copy, Debug)]
pub struct FileQuestion<'a> {
    pub usage: FileUse,
    pub title: &'a str,
    pub filters: &'a [FileFilter<'a>],
    /// The filter chosen at first, counted from 0.
    pub filter: usize,
    /// The name offered, or the folder it starts in, or both: a full path.
    pub place: &'a str,
}

impl FileQuestion<'_> {
    /// The folder it starts in and the name it offers.
    pub(crate) fn start(&self) -> (Option<&Path>, &str) {
        let place = Path::new(self.place);
        if self.place.is_empty() {
            return (None, "");
        }
        if self.place.ends_with(['/', '\\']) || place.is_dir() {
            return (Some(place).filter(|folder| folder.is_dir()), "");
        }
        let name = place.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        (place.parent().filter(|folder| folder.is_dir()), name)
    }

    /// The extension a name gets that is typed without one: that of the filter chosen at first.
    pub(crate) fn extension(&self) -> &str {
        let first = self.filters.get(self.filter).and_then(|filter| filter.patterns.split(';').next());
        first.and_then(|pattern| pattern.strip_prefix("*.")).filter(|rest| !rest.contains(['*', '?'])).unwrap_or_default()
    }
}

/// What a `message` box offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    Ok,
    OkCancel,
    YesNo,
    /// Yes and No, where Enter answers No: Yes gives something up.
    NoYes,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: what our own dialogs name their file types.
    #[test]
    fn a_file_type_names_the_files_it_looks_for() {
        let addins = FileFilter { name: "Add-ins", patterns: "*.xll;*.xlam" };
        let template = FileFilter { name: "Excel Template (*.xltx)", patterns: "*.xltx" };
        labelled(&[addins, template], |filters| {
            assert_eq!(filters.iter().map(|filter| filter.name).collect::<Vec<_>>(), ["Add-ins (*.xll; *.xlam)", "Excel Template (*.xltx)"]);
            assert_eq!(filters[0].patterns, addins.patterns);
        });
    }

    /// Native-only: looks at folders.
    #[test]
    fn a_dialog_starts_in_the_folder_its_place_names() {
        let folder = std::env::temp_dir();
        let file = folder.join("Report.csv");
        let texts = [FileFilter { name: "Text", patterns: "*.csv;*.txt" }, FileFilter { name: "All", patterns: "*.*" }];
        let mut question = FileQuestion { usage: FileUse::Save, title: "", filters: &texts, filter: 0, place: file.to_str().unwrap() };
        assert_eq!(question.start(), (Some(folder.as_path()), "Report.csv"));
        assert_eq!(question.extension(), "csv");
        question.filter = 1;
        question.place = folder.to_str().unwrap();
        assert_eq!(question.start(), (Some(folder.as_path()), ""));
        assert_eq!(question.extension(), "");
        question.place = "Report.csv";
        assert_eq!(question.start(), (None, "Report.csv"));
        question.place = "/no such folder/";
        assert_eq!(question.start(), (None, ""));
    }
}

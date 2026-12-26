//! The arguments of `Application.GetOpenFilename`, `GetSaveAsFilename` and `FileDialog`.

/// One entry of the dialog's list of file types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileType {
    /// What the list shows.
    pub label: String,
    /// Patterns such as `*.txt`.
    pub patterns: Vec<String>,
}

/// What the macro asked the dialog for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDialog {
    /// `GetSaveAsFilename`: the person names a file to write.
    pub save: bool,
    /// The folder picker of `FileDialog`: the person chooses a folder, and the types say nothing.
    pub folder: bool,
    /// The text of the title bar, when the macro gives one.
    pub title: Option<String>,
    /// The file types to choose from.
    pub types: Vec<FileType>,
    /// The type chosen at first, counted from 1.
    pub type_index: u32,
    /// The name suggested for the file to save, which without one is the workbook's. For the others the folder, or the file
    /// in its folder, that the dialog starts with.
    pub suggested: Option<String>,
    /// More than one file may be chosen.
    pub multi_select: bool,
}

/// The types in a `FileFilter`: pairs of a label and its patterns, separated by commas, with semicolons between the
/// patterns of one type (Microsoft Learn, Application.GetOpenFilename method). `None` when a label has no patterns.
/// A list that is left out is all files.
pub fn file_types(filter: Option<&str>) -> Option<Vec<FileType>> {
    let parts: Vec<_> = filter.unwrap_or("All Files (*.*),*.*").split(',').map(str::trim).collect();
    let (pairs, rest) = parts.as_chunks::<2>();
    rest.is_empty().then(|| {
        pairs.iter().map(|[label, patterns]| FileType {
            label: (*label).to_owned(),
            patterns: patterns.split(';').map(|pattern| pattern.trim().to_owned()).collect(),
        }).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_filter_is_pairs_of_a_label_and_its_patterns() {
        let types = |filter| file_types(filter).map(|types| {
            types.into_iter().map(|kind| (kind.label, kind.patterns.join("|"))).collect::<Vec<_>>()
        });
        let pair = |label: &str, patterns: &str| (label.to_owned(), patterns.to_owned());
        assert_eq!(types(None), Some(vec![pair("All Files (*.*)", "*.*")]));
        assert_eq!(types(Some("Visual Basic Files (*.bas; *.txt),*.bas;*.txt,Text,*.txt")),
            Some(vec![pair("Visual Basic Files (*.bas; *.txt)", "*.bas|*.txt"), pair("Text", "*.txt")]));
        assert_eq!(types(Some("Text")), None);
    }
}

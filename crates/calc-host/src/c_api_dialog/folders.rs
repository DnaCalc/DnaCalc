//! The lists of files and folders in a dialog box (items 18, 19 and 20). They show the folder that the program works in,
//! and a choice of another one moves the program there, because add-ins ask their system for it afterwards.

use std::path::{Path, PathBuf};

/// Whether a file name fits a pattern with `*` and `?`. Capital and small letters are the same.
fn fits(name: &[char], pattern: &[char]) -> bool {
    match (pattern.split_first(), name.split_first()) {
        (None, rest) => rest.is_none(),
        (Some(('*', left)), _) => (0..=name.len()).any(|skip| fits(&name[skip..], left)),
        (Some((wanted, left)), Some((own, rest))) => (*wanted == '?' || wanted == own) && fits(rest, left),
        (Some(_), None) => false,
    }
}

fn letters(text: &str) -> Vec<char> {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// The names in a folder that are not hidden, sorted as people do.
fn names(folder: &Path, folders: bool) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries.filter(|entry| entry.path().is_dir() == folders && !hidden(entry)).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort_by_cached_key(|name| letters(name));
    names
}

#[cfg(windows)]
fn hidden(entry: &std::fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_HIDDEN and FILE_ATTRIBUTE_SYSTEM.
    entry.metadata().is_ok_and(|about| about.file_attributes() & 0x6 != 0)
}

#[cfg(not(windows))]
fn hidden(entry: &std::fs::DirEntry) -> bool {
    entry.file_name().to_string_lossy().starts_with('.')
}

pub(super) fn current() -> Option<PathBuf> {
    std::env::current_dir().ok()
}

/// The files of a folder that fit the pattern in the edit box. `*.*` is every file.
pub(super) fn files(folder: &Path, pattern: &str) -> Vec<String> {
    let pattern = letters(if pattern.trim() == "*.*" { "*" } else { pattern.trim() });
    let mut names = names(folder, false);
    names.retain(|name| fits(&letters(name), &pattern));
    names
}

/// The folder above, the folders in this one, and the drives of Windows, as Excel writes them.
pub(super) fn folders(folder: &Path) -> Vec<String> {
    let above = folder.parent().map(|_| "[..]".to_owned());
    let drives = ('a'..='z').filter(|letter| cfg!(windows) && Path::new(&format!("{letter}:\\")).exists()).map(|letter| format!("[-{letter}-]"));
    above.into_iter().chain(names(folder, true).into_iter().map(|name| format!("[{name}]"))).chain(drives).collect()
}

/// Go where a row of [`folders`] leads. `None`: that folder can't be opened.
pub(super) fn enter(folder: &Path, row: &str) -> Option<PathBuf> {
    let name = row.strip_prefix('[')?.strip_suffix(']')?;
    let drive = name.strip_prefix('-').and_then(|name| name.strip_suffix('-')).filter(|name| cfg!(windows) && name.len() == 1);
    let next = match (name, drive) {
        ("..", _) => folder.parent()?.to_path_buf(),
        (_, Some(drive)) => PathBuf::from(format!("{}:\\", drive.to_uppercase())),
        _ => folder.join(name),
    };
    std::fs::read_dir(&next).ok()?;
    std::env::set_current_dir(&next).ok()?;
    Some(next)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// Native-only: a page has no folders.
    #[test]
    fn a_folder_is_listed_as_excel_does() {
        let own = std::env::temp_dir().join(format!("dnacalc-dialog-{}", std::process::id()));
        std::fs::create_dir_all(own.join("Beta")).unwrap();
        std::fs::create_dir_all(own.join("alpha")).unwrap();
        for file in ["two.txt", "One.TXT", "numbers.dat", "plain"] {
            std::fs::write(own.join(file), "").unwrap();
        }
        assert_eq!(files(&own, "*.*"), ["numbers.dat", "One.TXT", "plain", "two.txt"]);
        assert_eq!(files(&own, "*.txt"), ["One.TXT", "two.txt"]);
        assert_eq!(files(&own, "t?o.*"), ["two.txt"]);
        assert_eq!(folders(&own)[..3], ["[..]", "[alpha]", "[Beta]"]);
        assert_eq!(enter(&own, "[nowhere]"), None);
        std::fs::remove_dir_all(&own).unwrap();
    }
}

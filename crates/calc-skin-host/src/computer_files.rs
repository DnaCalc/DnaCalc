//! The computer's own files, as an add-in's calls on Excel's objects reach them.

use calc_host::automation::WorkbookFiles;
use calc_object_model::AutoError;
use std::path::Path;

/// A workbook that a person's formula names, from the computer's own files. No device or pipe is opened.
#[must_use]
pub fn read_linked_file(path: &str) -> Option<Vec<u8>> {
    std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file)?;
    std::fs::read(path).ok()
}

/// The files of an add-in's own code or of another program, which run with the person's rights.
pub struct ComputerFiles;

impl WorkbookFiles for ComputerFiles {
    fn full_path(&self, path: &str) -> String {
        std::path::absolute(path).map_or_else(|_| path.to_owned(), |full| full.display().to_string())
    }
    fn exists(&self, path: &str) -> bool {
        Path::new(path).exists()
    }
    fn read(&self, path: &str) -> Option<Result<Vec<u8>, AutoError>> {
        Some(std::fs::read(path).map_err(|why| {
            let text = match why.kind() {
                std::io::ErrorKind::NotFound => {
                    format!("Sorry, we couldn't find {path}. Is it possible it was moved, renamed or deleted?")
                }
                _ => format!("Cannot read {path}: {why}"),
            };
            AutoError::excel(1004, text)
        }))
    }
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError> {
        std::fs::write(path, bytes).map_err(|why| AutoError::excel(1004, format!("Cannot write {path}: {why}")))
    }
    fn of_program(&self) -> bool {
        true
    }
}

//! What this person chose for each workbook (dc-15dk, dc-hsa5.12): `workbooks.json` in the settings folder.

use calc_macro_security::MacroSecurity;
use calc_skin_host::{WindowsCompatibility, WorkbookChoice, WorkbookChoices};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap, path::{Path, PathBuf}};

pub(crate) struct ChosenWorkbooks {
    file: PathBuf,
    workbooks: RefCell<BTreeMap<String, (String, WorkbookChoice)>>,
    /// `--windows-compatibility`: every workbook of this run.
    every: bool,
}

/// Two ways to write one path are one workbook where the file system says so.
fn key(workbook: &str) -> String {
    if cfg!(windows) { workbook.replace('/', "\\").to_lowercase() } else { workbook.to_owned() }
}

impl ChosenWorkbooks {
    /// A list that is not there yet, or that nobody can read, is empty.
    pub(crate) fn read(settings: &Path, every: bool) -> Self {
        let file = settings.join("workbooks.json");
        let line = |line: &Value| {
            let path = line["path"].as_str()?.to_owned();
            let choice = WorkbookChoice {
                security: line["security"].as_str().and_then(MacroSecurity::parse),
                fingerprint: line["sha256"].as_str().map(str::to_owned),
                windows_compatibility: line["windows"].as_bool().unwrap_or_default(),
                formulas_limited: line["formulas_limited"].as_bool().unwrap_or_default(),
            };
            Some((key(&path), (path, choice)))
        };
        let workbooks = std::fs::read(&file).ok()
            .and_then(|text| serde_json::from_slice::<Value>(&text).ok())
            .and_then(|list| Some(list["workbooks"].as_array()?.iter().filter_map(line).collect()))
            .unwrap_or_default();
        Self { file, workbooks: RefCell::new(workbooks), every }
    }

    fn write(&self, workbooks: &BTreeMap<String, (String, WorkbookChoice)>) -> std::io::Result<()> {
        let lines: Vec<_> = workbooks.values().map(|(path, choice)| json!({
            "path": path,
            "security": choice.security.map(MacroSecurity::key),
            "sha256": choice.fingerprint,
            "windows": choice.windows_compatibility,
            "formulas_limited": choice.formulas_limited,
        })).collect();
        let text = serde_json::to_string_pretty(&json!({ "workbooks": lines })).expect("a list of text");
        // Whole or not at all: a program that ends while it writes leaves the list before.
        let next = self.file.with_extension("json.new");
        self.file.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        std::fs::write(&next, text)?;
        std::fs::rename(&next, &self.file)
    }
}

impl WorkbookChoices for ChosenWorkbooks {
    fn windows_compatibility(&self) -> WindowsCompatibility {
        match self.every {
            _ if cfg!(windows) => WindowsCompatibility::NoChoice,
            true => WindowsCompatibility::Always,
            false => WindowsCompatibility::PerWorkbook,
        }
    }

    fn read(&self, workbook: &str) -> WorkbookChoice {
        self.workbooks.borrow().get(&key(workbook)).map(|(_, choice)| choice.clone()).unwrap_or_default()
    }

    fn keep(&self, workbook: &str, choice: &WorkbookChoice) -> Result<(), String> {
        let mut next = self.workbooks.borrow().clone();
        if choice.is_empty() {
            next.remove(&key(workbook));
        } else {
            next.insert(key(workbook), (workbook.to_owned(), choice.clone()));
        }
        if next != *self.workbooks.borrow() {
            self.write(&next).map_err(|why| format!("The choice could not be stored: {why}"))?;
            *self.workbooks.borrow_mut() = next;
        }
        Ok(())
    }

    fn file(&self, workbook: &str) -> (calc_host_vba::FileOrigin, Option<Vec<u8>>) {
        calc_platform_desktop::origin::open_file(Path::new(workbook))
            .map_or((calc_host_vba::FileOrigin::Unknown, None), |file| (file.origin, Some(file.bytes)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_are_kept_for_one_file() {
        let folder = std::env::temp_dir().join(format!("dna-calc-workbooks-{}", std::process::id()));
        let (book, other) = ("/a/Book.xlsm", "/a/Other.xlsm");
        let choice = WorkbookChoice {
            security: Some(MacroSecurity::Guarded),
            fingerprint: Some("ab12".into()),
            windows_compatibility: true,
            formulas_limited: false,
        };
        let kept = ChosenWorkbooks::read(&folder, false);
        assert_eq!(kept.read(book), WorkbookChoice::default());
        kept.keep(book, &choice).unwrap();
        let again = ChosenWorkbooks::read(&folder, false);
        assert_eq!((again.read(book), again.read(other)), (choice, WorkbookChoice::default()));
        let windows = WorkbookChoice { windows_compatibility: true, ..Default::default() };
        again.keep(book, &windows).unwrap();
        assert_eq!(ChosenWorkbooks::read(&folder, false).read(book), windows);
        let limited = WorkbookChoice { formulas_limited: true, ..Default::default() };
        again.keep(book, &limited).unwrap();
        assert_eq!(ChosenWorkbooks::read(&folder, false).read(book), limited);
        again.keep(book, &WorkbookChoice::default()).unwrap();
        assert_eq!(ChosenWorkbooks::read(&folder, false).read(book), WorkbookChoice::default());
        std::fs::write(folder.join("workbooks.json"), "{ not a list").unwrap();
        assert_eq!(ChosenWorkbooks::read(&folder, false).read(book), WorkbookChoice::default());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

//! Which workbooks this person gave Windows compatibility (dc-hsa5.12): `windows-compatibility.json` in the settings
//! folder. Off Windows only, where there is a choice.

use calc_skin_host::CompatibilityRecord;
use std::{cell::RefCell, collections::BTreeSet, path::{Path, PathBuf}};

pub(crate) struct CompatibleWorkbooks {
    file: PathBuf,
    workbooks: RefCell<BTreeSet<String>>,
    /// `--windows-compatibility`: every workbook of this run.
    every: bool,
}

impl CompatibleWorkbooks {
    /// A list that is not there yet, or that nobody can read, is empty.
    pub(crate) fn read(settings: &Path, every: bool) -> Self {
        let file = settings.join("windows-compatibility.json");
        let workbooks = std::fs::read(&file).ok()
            .and_then(|text| serde_json::from_slice::<serde_json::Value>(&text).ok())
            .and_then(|list| Some(list["workbooks"].as_array()?.iter().filter_map(|path| path.as_str().map(str::to_owned)).collect()))
            .unwrap_or_default();
        Self { file, workbooks: RefCell::new(workbooks), every }
    }

    fn write(&self, workbooks: &BTreeSet<String>) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(&serde_json::json!({ "workbooks": workbooks })).expect("a list of text");
        // Whole or not at all: a program that ends while it writes leaves the list before.
        let next = self.file.with_extension("json.new");
        self.file.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        std::fs::write(&next, text)?;
        std::fs::rename(&next, &self.file)
    }
}

impl CompatibilityRecord for CompatibleWorkbooks {
    fn is_on(&self, workbook: Option<&str>) -> bool {
        self.every || workbook.is_some_and(|path| self.workbooks.borrow().contains(path))
    }

    fn choose(&self, workbook: &str, on: bool) -> Result<(), String> {
        if self.every {
            return match on {
                true => Ok(()),
                false => Err("DNA Calc was started with --windows-compatibility, which holds for every workbook of this run.".into()),
            };
        }
        let mut next = self.workbooks.borrow().clone();
        let changed = if on { next.insert(workbook.to_owned()) } else { next.remove(workbook) };
        if changed {
            self.write(&next).map_err(|why| format!("The choice could not be stored: {why}"))?;
            *self.workbooks.borrow_mut() = next;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_is_kept_for_one_file() {
        let folder = std::env::temp_dir().join(format!("dna-calc-compatibility-{}", std::process::id()));
        let kept = CompatibleWorkbooks::read(&folder, false);
        assert!(!kept.is_on(Some("/a/Book.xlsm")) && !kept.is_on(None));
        kept.choose("/a/Book.xlsm", true).unwrap();
        let again = CompatibleWorkbooks::read(&folder, false);
        assert!(again.is_on(Some("/a/Book.xlsm")) && !again.is_on(Some("/a/Other.xlsm")));
        again.choose("/a/Book.xlsm", false).unwrap();
        assert!(!CompatibleWorkbooks::read(&folder, false).is_on(Some("/a/Book.xlsm")));
        let every = CompatibleWorkbooks::read(&folder, true);
        assert!(every.is_on(None) && every.choose("/a/Book.xlsm", false).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

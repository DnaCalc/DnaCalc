//! The VBA add-ins one program has loaded (dc-flud4): each file once, and no two with a function of the same name.

use crate::{Placement, ProjectGrant, VbaAddin};
use calc_host::CallableTable;

/// The most steps one call of a workbook's or an add-in's code may take in the program's windows. A running
/// macro cannot be stopped there, so this is what ends an endless loop: after 2 to 6 seconds of plain VBA
/// (measured on Linux and in WebAssembly, 2026-12-23), and later where each round works on cells. A loop of
/// a million rounds takes 3 to 5 million steps.
pub const MACRO_STEPS: u64 = 50_000_000;

/// Whether a file name is a VBA add-in's.
pub fn is_vba_addin(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        ["xla", "xlam"].iter().any(|kind| extension.eq_ignore_ascii_case(kind))
    })
}

/// The file of an add-in, as the program read it.
pub struct VbaAddinFile<'a> {
    /// What tells this file from others: its canonical path, or its name when it has none.
    pub key: &'a str,
    pub name: &'a str,
    /// What its code reads as `ThisWorkbook.FullName`.
    pub full_name: &'a str,
    pub bytes: Vec<u8>,
    /// The `.intellisense.xml` file beside it, which describes its functions, where the program can read it.
    pub function_info: Option<Vec<u8>>,
}

pub struct LoadedVbaAddin {
    key: String,
    name: String,
    addin: VbaAddin,
    notes: Vec<String>,
}

impl LoadedVbaAddin {
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn addin(&self) -> &VbaAddin {
        &self.addin
    }

    /// What its events reported while it loaded.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The names of its worksheet functions, in the order of its code.
    pub fn functions(&self) -> Vec<String> {
        self.addin
            .functions()
            .registrations()
            .filter(|(provider, name)| provider.is_none() && !name.contains('.'))
            .map(|(_, name)| name.to_owned())
            .collect()
    }
}

/// The loaded VBA add-ins in load order. Each is a hidden workbook in the program's runtime; dropping one takes
/// its workbook out.
#[derive(Default)]
pub struct VbaAddins {
    loaded: Vec<LoadedVbaAddin>,
}

impl VbaAddins {
    pub fn is_empty(&self) -> bool {
        self.loaded.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &LoadedVbaAddin> {
        self.loaded.iter()
    }

    pub fn get(&self, key: &str) -> Option<&LoadedVbaAddin> {
        self.loaded.iter().find(|entry| entry.key == key)
    }

    /// Load `file`, run `Workbook_Open` and, when `install`, `Workbook_AddinInstall`. `base` holds the functions
    /// of the program's other add-ins: a name that is taken there or here is refused before any of the file's
    /// code runs.
    pub fn load(
        &mut self,
        file: VbaAddinFile<'_>,
        placement: &Placement,
        grant: &ProjectGrant,
        base: &CallableTable,
        install: bool,
        max_steps: u64,
    ) -> Result<&LoadedVbaAddin, String> {
        if self.get(file.key).is_some() {
            return Err(format!("{} is already loaded", file.name));
        }
        let docs = file.function_info
            .and_then(|bytes| calc_host::function_info(&bytes).ok())
            .unwrap_or_default();
        let name = file.name.to_owned();
        let addin = VbaAddin::prepare(placement, file.name, file.full_name, file.bytes, grant, max_steps)?.documented(docs);
        self.functions(base)?
            .add_from(&addin.functions())
            .map_err(|why| format!("Another add-in already has a function of the same name ({why})"))?;
        let notes = addin.install(install);
        self.loaded.push(LoadedVbaAddin { key: file.key.to_owned(), name, addin, notes });
        Ok(self.loaded.last().expect("it was added"))
    }

    /// `base` and the functions of every add-in here.
    pub fn functions(&self, base: &CallableTable) -> Result<CallableTable, String> {
        let mut functions = base.clone();
        for entry in &self.loaded {
            let mut own = entry.addin.functions();
            // In a formula a function is known by the add-in, and the module only tells two of one name apart.
            own.map_origins(|origin| format!("VBA add-in {}, {origin}", entry.name));
            functions.add_from(&own).map_err(|why| format!("{}: {why}", entry.key))?;
        }
        Ok(functions)
    }

    /// Run the add-in's closing handlers and take it out. Its `Workbook_BeforeClose` can refuse. The program
    /// publishes [`Self::functions`] again and then drops what this returns, which ends the add-in's workbook.
    pub fn unload(&mut self, key: &str) -> Result<LoadedVbaAddin, String> {
        let index = self.loaded.iter().position(|entry| entry.key == key).ok_or("The add-in is not loaded")?;
        let mut notes = self.loaded[index].addin.uninstall()?;
        let mut entry = self.loaded.remove(index);
        std::mem::swap(&mut entry.notes, &mut notes);
        Ok(entry)
    }
}

//! The VBA add-ins (`.xlam`, `.xla`) `--xll` names. Each is a hidden workbook in the application's
//! runtime, as `dnacalc --addin` loads one, so its code reads `ThisWorkbook` and `Application`.
use calc_host::{CallableTable, automation::HostRuntime};
use std::{path::{Path, PathBuf}, rc::Rc};

/// The most steps one call of an add-in's function may take: `dnacalc`'s default.
const STEP_BUDGET: u64 = 50_000_000;

/// The VBA add-ins loaded, in load order. Dropping it takes their workbooks out of the runtime.
#[derive(Default)]
pub(crate) struct VbaAddins {
    loaded: Vec<(PathBuf, calc_host_vba::VbaAddin)>,
}

/// Whether `path` names a VBA add-in rather than a native one.
#[cfg(windows)]
pub(crate) fn is_vba_addin(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["xla", "xlam"].iter().any(|kind| extension.eq_ignore_ascii_case(kind))
    })
}

impl VbaAddins {
    /// Installs the add-in at `path` as Excel's Add-ins dialog does (`Workbook_Open`, then
    /// `Workbook_AddinInstall`) and returns what its events reported. Naming the file on the command
    /// line enables it, so it loads at the level Off too, and then under the Guarded policy.
    pub(crate) fn load(
        &mut self,
        runtime: &Rc<HostRuntime>,
        level: calc_macro_security::MacroSecurity,
        path: &Path,
    ) -> Result<Vec<String>, String> {
        let named = |why: String| format!("{}: {why}", path.display());
        let file = std::fs::canonicalize(path).map_err(|why| named(why.to_string()))?;
        if self.loaded.iter().any(|(held, _)| *held == file) {
            return Err(named("the add-in is already loaded".into()));
        }
        let bytes = std::fs::read(&file).map_err(|why| named(why.to_string()))?;
        let policy = level.vba_policy().unwrap_or(calc_macro_security::VbaPolicy::Guarded);
        let grant = calc_host_vba::ProjectGrant::trust_all("--xll", policy);
        let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let addin = calc_host_vba::VbaAddin::prepare(
            &calc_host_vba::Placement::new_book_in(runtime),
            &name,
            &calc_host_vba::excel_path(&file),
            bytes,
            &grant,
            STEP_BUDGET,
        )
        .map_err(named)?;
        // A name another add-in holds is refused before any of this one's code runs.
        let mut functions = CallableTable::default();
        self.add_functions(&mut functions)?;
        functions.add_from(&addin.functions()).map_err(named)?;
        let notes = addin.install(true);
        self.loaded.push((file, addin));
        Ok(notes)
    }

    /// Adds the add-ins' worksheet functions to `functions` (the native add-ins').
    pub(crate) fn add_functions(&self, functions: &mut CallableTable) -> Result<(), String> {
        self.loaded.iter().try_for_each(|(path, addin)| {
            functions.add_from(&addin.functions()).map_err(|why| format!("{}: {why}", path.display()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_doc::{SaveFormat, SavePolicy, SourceModule, SourceModuleKind, SpreadsheetFormat};
    use std::sync::Arc;

    fn xlam(module: &str) -> Vec<u8> {
        let book = calc_doc::source_vba_package(&[
            SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: module },
            SourceModule { name: "ThisWorkbook", kind: SourceModuleKind::Workbook, source: "" },
        ])
        .unwrap();
        let source = calc_doc::open(Arc::new(calc_doc::MemorySource::new(book)), &Default::default()).unwrap();
        let policy = SavePolicy { format: SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam), ..Default::default() };
        let mut bytes = Vec::new();
        calc_doc::write(calc_doc::prepare_save(&source.snapshot(), &policy).unwrap(), &mut bytes).unwrap();
        bytes
    }

    /// A function that opens a file beside its add-in, as Yahoo Finance's does with its database,
    /// reads `ThisWorkbook.Path`; before, the desktop's add-ins had no workbook and it was refused.
    #[test]
    fn an_addin_reads_its_own_workbooks_place() {
        let folder = std::env::temp_dir().join(format!("dnacalc-vba-addins-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("Beside.xlam");
        std::fs::write(&file, xlam(
            "Public Function Beside() As String\n Beside = ThisWorkbook.Path & \"|\" & ThisWorkbook.Name\nEnd Function\n",
        )).unwrap();
        let runtime = HostRuntime::new();
        let mut addins = VbaAddins::default();
        let level = calc_macro_security::MacroSecurity::Unguarded;
        assert_eq!(addins.load(&runtime, level, &file).unwrap(), Vec::<String>::new());
        assert!(addins.load(&runtime, level, &file).unwrap_err().contains("already loaded"));
        let mut functions = CallableTable::default();
        addins.add_functions(&mut functions).unwrap();

        let blank = Arc::new(calc_host::MemorySource::new(calc_host::blank_package()));
        let mut book = calc_host::HostSession::open(blank, &Default::default(), Default::default()).unwrap();
        book.set_user_functions(functions);
        let at = calc_host::value::CellKey::new(book.host().sheets()[0].id(), 1, 1).unwrap();
        assert!(book.dispatch(calc_host::SkinIntent::EnterCell { at, text: "=Beside()".into() }).accepted());
        while book.has_pending_calculation() {
            book.advance_calculation();
        }
        let page = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
        let calc_host::ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else {
            panic!("{:?}", page.cells()[0].value());
        };
        let place = calc_host_vba::excel_path(&std::fs::canonicalize(&folder).unwrap());
        assert_eq!(value.as_text().unwrap().to_string_lossy(), format!("{place}|Beside.xlam"));
        drop(addins);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

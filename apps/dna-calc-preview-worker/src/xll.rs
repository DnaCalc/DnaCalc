//! Add-ins written against the Excel C API and rebuilt as one `.wasm` file, and Excel-DNA add-ins published for a
//! browser as a `.zip` with their .NET runtime.

use calc_doc::{PackageLimits, archive_files};
use calc_host::{CallableTable, value::CalcValue};
use calc_skin::AddinFeatures;
use calc_skin_host::{AddinDesk, RibbonPress, XllRibbon};
use calc_xll_page::{AddinLink, PageXll, dotnet_package};
use std::rc::Rc;

/// A published runtime is some 180 files and 30 MB.
const LIMITS: PackageLimits = PackageLimits {
    max_package_bytes: 128 << 20,
    max_entries: 2_000,
    max_part_bytes: 64 << 20,
    max_expanded_bytes: 256 << 20,
    expansion_ratio_floor: 1 << 20,
    max_expansion_ratio: 200,
};

/// Starts an add-in from its `.wasm` file or its package, in a Worker of its own.
pub type StartXll = fn(&[u8]) -> Result<Rc<dyn AddinLink>, String>;

struct Loaded {
    id: String,
    addin: PageXll,
    functions: CallableTable,
    ribbon: XllRibbon,
}

/// The loaded C API add-ins of one page.
#[derive(Default)]
pub struct XllAddins {
    pub(crate) start: Option<StartXll>,
    loaded: Vec<Loaded>,
}

impl XllAddins {
    pub(crate) fn add_to(&self, table: &mut CallableTable) {
        for addin in &self.loaded {
            table.add_from(&addin.functions).expect("a load that clashes is refused");
        }
    }

    /// Start the add-in beside the functions of the add-ins already loaded. Returns what it gives the
    /// workbook, and what of it a page does not have.
    pub(crate) fn load(
        &mut self,
        id: &str,
        name: &str,
        bytes: &[u8],
        mut functions: CallableTable,
    ) -> Result<(AddinFeatures, Vec<String>), String> {
        let package = if bytes.starts_with(b"PK") { Some(dotnet_package(&archive_files(bytes.to_vec(), &LIMITS)?)) } else { None };
        if package.is_none() && !bytes.starts_with(b"\0asm") {
            return Err("An XLL is a Windows program file, and a page cannot run one. Load it in DNA Calc for Windows, \
                        or rebuild it from its source for a browser."
                .into());
        }
        let start = self.start.ok_or("This page cannot run add-ins.")?;
        let addin = PageXll::open(name, start(package.as_deref().unwrap_or(bytes))?)?;
        let own = addin.functions()?;
        if let Err(why) = calc_skin_host::join_functions(&mut functions, &own) {
            addin.close();
            return Err(why);
        }
        let told = (AddinFeatures::of(addin.names(), false).with_commands(addin.commands()), addin.notes());
        self.loaded.push(Loaded { id: id.into(), addin, functions: own, ribbon: XllRibbon::default() });
        Ok(told)
    }

    pub(crate) fn get(&self, id: &str) -> Option<&PageXll> {
        self.loaded.iter().find(|loaded| loaded.id == id).map(|loaded| &loaded.addin)
    }

    /// Show on `desk` what the add-in has on the ribbon now.
    pub(crate) fn show_ribbon(&mut self, id: &str, desk: &AddinDesk) -> Result<(), String> {
        let Some(loaded) = self.loaded.iter_mut().find(|loaded| loaded.id == id) else { return Ok(()) };
        let read = loaded.ribbon.show(loaded.addin.ribbon());
        desk.set_ribbon(id, loaded.ribbon.controls());
        read
    }

    /// The command that a press on the add-in's ribbon runs. The add-in hears what was pressed.
    pub(crate) fn pressed(&mut self, id: &str, press: &RibbonPress) -> Result<String, String> {
        let loaded = self.loaded.iter_mut().find(|loaded| loaded.id == id).ok_or("The add-in is not loaded.")?;
        let run = loaded.ribbon.press(press)?;
        if let Some(event) = run.event {
            loaded.addin.tell_ribbon(event);
        }
        Ok(run.command)
    }

    /// The results of asynchronous functions, by the request that waits for each.
    pub(crate) fn take_settled(&self) -> Vec<(u64, CalcValue)> {
        self.loaded.iter().flat_map(|loaded| loaded.addin.take_settled()).collect()
    }

    /// Take the add-in out. The page publishes [`Self::add_to`] again and then closes what this returns.
    pub(crate) fn take(&mut self, id: &str) -> Option<PageXll> {
        let index = self.loaded.iter().position(|addin| addin.id == id)?;
        Some(self.loaded.remove(index).addin)
    }
}

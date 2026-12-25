//! What the page's worker does with the add-ins a person asks for.

use crate::{OfficeAddins, XllAddins};
use calc_host::CallableTable;
use calc_skin::{AddinFeatures, AddinKind, AddinSummary, MacroPolicy, MacroSecurity, WorkbookId};
use calc_skin_host::{AddinDesk, AddinLoad, AddinLoaded, AddinMacros, AddinProvider, AddinUnloaded, PageAddins, RibbonPress, SkinHost};

/// Loads what a page sends: Office Add-ins and rebuilt C API add-ins here, everything else as [`PageAddins`].
pub(crate) struct WorkerAddins<'a> {
    pub office: &'a mut OfficeAddins,
    pub xll: &'a mut XllAddins,
    pub page: PageAddins<'a>,
    pub macros: &'a AddinMacros,
    pub host: &'a SkinHost,
    pub desk: &'a AddinDesk,
}

/// The functions of the add-ins that run in Workers.
pub(crate) fn functions(office: &OfficeAddins, xll: &XllAddins) -> CallableTable {
    let mut table = CallableTable::default();
    office.add_to(&mut table);
    xll.add_to(&mut table);
    table
}

impl WorkerAddins<'_> {
    fn publish(&mut self) -> Result<(), String> {
        self.page.base = functions(self.office, self.xll);
        self.page.vba.functions(&self.page.base).and_then(&mut *self.page.publish)
    }

    fn held(kind: AddinKind, content: Option<&[u8]>, policy: MacroPolicy, approved: bool) -> Option<AddinLoaded> {
        if policy.level() == MacroSecurity::Off {
            return Some(AddinLoaded::Failed(
                "Macro security is Off. Open Macros, choose Guarded, then load the add-in.".into(),
            ));
        }
        let sees = match kind {
            AddinKind::Xll => {
                "This add-in runs code that DNA Calc has not checked. Its functions can read the cells of your \
                 workbook, and its commands can change it when you run them. It reaches neither your files nor the \
                 network."
            }
            _ if content.is_some_and(OfficeAddins::has_pages) => {
                "This add-in runs JavaScript that DNA Calc has not checked. Its task pane and buttons can read and \
                 change your whole workbook while they are open. It reaches neither your files nor the network."
            }
            _ => {
                "This add-in runs JavaScript that DNA Calc has not checked. It sees the values its functions are \
                 given, but not the rest of your workbook, your files or the network."
            }
        };
        (!approved).then(|| AddinLoaded::Held(format!("{sees} Load it only if you trust where it came from.")))
    }

    /// Take the add-in's functions out of every workbook, and then end it.
    fn take(&mut self, addin: &AddinSummary) -> Option<Vec<String>> {
        let (script, xll) = (self.office.take(&addin.id), self.xll.take(&addin.id));
        if script.is_none() && xll.is_none() {
            return None;
        }
        self.macros.forget(&addin.id);
        self.host.unload_provider(&addin.id);
        let mut notes: Vec<String> = self.publish().err().into_iter().collect();
        notes.extend(xll.into_iter().flat_map(|xll| xll.close()));
        Some(notes)
    }
}

impl AddinProvider for WorkerAddins<'_> {
    fn browse(&mut self) -> Result<Option<AddinSummary>, String> {
        self.page.browse()
    }

    fn load(&mut self, load: AddinLoad<'_>) -> AddinLoaded {
        let kind = load.addin.kind;
        if !matches!(kind, AddinKind::Office | AddinKind::Xll) {
            return self.page.load(load);
        }
        if let Some(why) = Self::held(kind, load.content.as_ref().map(|bytes| &bytes[..]), load.policy, load.approved) {
            return why;
        }
        let Some(bytes) = load.content else {
            return AddinLoaded::Failed("The add-in's file is gone. Choose it again.".into());
        };
        let (id, beside) = (&load.addin.id, functions(self.office, self.xll));
        let loaded = match kind {
            AddinKind::Xll => self.xll.load(id, &load.addin.place, bytes, beside),
            _ => self.office.load(id, bytes, beside).map(|gives| {
                self.desk.set_ribbon(id, gives.ribbon);
                (AddinFeatures::of(gives.functions, false).with_commands(gives.commands), gives.notes)
            }),
        };
        let (features, notes) = match loaded {
            Ok(loaded) => loaded,
            Err(why) => return AddinLoaded::Failed(why),
        };
        match self.publish() {
            Ok(()) => {
                let mut notes = notes;
                notes.extend(self.xll.show_ribbon(&load.addin.id, self.desk).err());
                AddinLoaded::Loaded { features, notes }
            }
            Err(why) => {
                self.take(load.addin);
                AddinLoaded::Failed(why)
            }
        }
    }

    fn run(&mut self, addin: &AddinSummary, command: &str, workbook: WorkbookId) -> Result<(), String> {
        if self.host.workbook() != workbook {
            return Err("The workbook it was asked for is closed.".into());
        }
        if addin.kind == AddinKind::Office {
            let pane = self.office.pane(&addin.id, command).ok_or("The add-in is not loaded.")?;
            return self.host.open_office_pane(pane);
        }
        let xll = self.xll.get(&addin.id).ok_or("The add-in is not loaded.")?;
        let ran = self.macros.run(self.host, Some(&addin.id), command, |workbook| xll.run(command, workbook.as_ref()));
        self.xll.show_ribbon(&addin.id, self.desk).and(ran)
    }

    fn press(&mut self, addin: &AddinSummary, press: &RibbonPress, workbook: WorkbookId) -> Result<(), String> {
        if addin.kind == AddinKind::Office {
            return self.run(addin, &press.control, workbook);
        }
        let command = self.xll.pressed(&addin.id, press)?;
        self.run(addin, &command, workbook)
    }

    fn unload(&mut self, addin: &AddinSummary) -> AddinUnloaded {
        if !matches!(addin.kind, AddinKind::Office | AddinKind::Xll) {
            return self.page.unload(addin);
        }
        match self.take(addin) {
            Some(notes) => AddinUnloaded::Unloaded { notes },
            None => AddinUnloaded::Refused("The add-in is not loaded.".into()),
        }
    }
}

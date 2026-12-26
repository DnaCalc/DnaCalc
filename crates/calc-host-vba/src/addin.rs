//! A file add-in is a workbook project in the application's ordinary VBA runtime.

use crate::{Placement, ProjectGrant, WorkbookEvents, prepare_file_project_with_events, ribbon::AddinRibbon};
use calc_host::{CallableDocs, CallableTable, HostSession, MemorySource, OpenPolicy, SpreadsheetFormat};
use std::{cell::RefCell, rc::Rc, sync::Arc};

/// A workbook project prepared for installation as an Excel add-in.
pub struct VbaAddin {
    runtime: Rc<calc_host::automation::HostRuntime>,
    events: Rc<WorkbookEvents>,
    session: Rc<RefCell<HostSession>>,
    ribbon: Result<Option<AddinRibbon>, String>,
    /// What stands beside its code about its functions.
    docs: Vec<CallableDocs>,
}

impl VbaAddin {
    /// Validate the add-in's package and compile its project. The caller checks the
    /// registration table before installing it and running its events. The add-in is a new workbook in
    /// the runtime of `placement`, with its files and policy.
    pub fn prepare(
        placement: &Placement,
        name: &str,
        full_name: &str,
        bytes: Vec<u8>,
        grant: &ProjectGrant,
        max_steps: u64,
    ) -> Result<Self, String> {
        let runtime = placement.runtime();
        let source = Arc::new(MemorySource::new(bytes).named(name));
        let mut session = HostSession::open(source, &OpenPolicy::default(), runtime.regional_options())
            .map_err(|why| why.to_string())?;
        if session.host().loaded().spreadsheet_format() != SpreadsheetFormat::Xlam {
            return Err("The file is not an Excel add-in workbook".into());
        }
        session.set_file_location(full_name.into());
        let placement = Placement::new_book_in(runtime).with_context(placement.context().clone());
        let events = prepare_file_project_with_events(
            &placement, grant, session.host(), full_name, max_steps, None, true,
        )
        .map_err(|why| why.to_string())?
        .ok_or("The add-in has no VBA project")?;
        let workbook = events.automation.workbook_identity().map_err(|why| why.description())?;
        let ribbon = session.host().loaded().ribbon().map(|definition| {
            definition.map(|definition| AddinRibbon::new(definition, workbook, events.automation.clone()))
        });
        let docs = session.host().function_docs();
        Ok(Self { runtime: runtime.clone(), events, session: Rc::new(RefCell::new(session)), ribbon, docs })
    }

    /// Adds what the `.intellisense.xml` file beside the add-in says. What the workbook itself says goes before it.
    pub fn documented(mut self, mut beside: Vec<CallableDocs>) -> Self {
        beside.append(&mut self.docs);
        self.docs = beside;
        self
    }

    /// The add-in's worksheet functions for publication to its consumers.
    pub fn functions(&self) -> CallableTable {
        let mut functions = self.events.functions();
        functions.document(&self.docs);
        functions
    }

    /// The installed workbook's identity and project for a view of its live session.
    pub fn editing_project(&self) -> Option<(u64, Rc<WorkbookEvents>)> {
        Some((self.events.automation.workbook_identity().ok()?, self.events.clone()))
    }

    /// Register the hidden workbook and deliver its file open and optional
    /// installation events. A refusing handler leaves a diagnostic for the owner.
    pub fn install(&self, user_install: bool) -> Vec<String> {
        self.events.clone().install(&mut self.session.borrow_mut());
        self.events.adopt_shared(self.session.clone(), false);
        let mut session = self.session.borrow_mut();
        let ribbon = match &self.ribbon {
            Ok(Some(ribbon)) => ribbon.initialize(&self.events, &mut session),
            Ok(None) => Ok(()),
            Err(why) => Err(why.clone()),
        };
        let mut notes: Vec<_> = ribbon.err().into_iter()
            .map(|why| format!("Ribbon onLoad: {why}"))
            .collect();
        session.notify_workbook_open();
        notes.extend(session.workbook_event_failures().failures.iter()
            .map(|failure| format!("Workbook_Open: {}", failure.reason)));
        if user_install && session.workbook_events_enabled()
            && let Some(source) = &self.events.book
            && let Err(why) = self.events.automation.with_event_session(&mut session, true, || {
                source.addin_install_model(self.events.max_steps)
            })
        {
            notes.push(format!("Workbook_AddinInstall: {why}"));
        }
        notes
    }

    /// Whether the file adds buttons to the ribbon.
    pub fn has_ribbon(&self) -> bool {
        matches!(self.ribbon, Ok(Some(_)))
    }

    /// Evaluate this add-in's ribbon presentation for the current workbook.
    pub fn ribbon_snapshot(&self) -> Option<(crate::RibbonDocument, Vec<String>)> {
        self.ribbon.as_ref().ok()?.as_ref()?
            .snapshot(&self.events, &mut self.session.borrow_mut())
    }

    /// Changes when [`Self::ribbon_snapshot`] gives something new: the add-in asked for it, or the person set a control.
    pub fn ribbon_revision(&self) -> u64 {
        self.ribbon.as_ref().ok().and_then(Option::as_ref).map_or(0, AddinRibbon::revision)
    }

    /// The menu `menu` of `shown` opens. Whether its content is asked for each time, and so again now.
    pub fn ribbon_opens(&self, shown: &crate::RibbonDocument, menu: &str) -> bool {
        self.ribbon.as_ref().ok().and_then(Option::as_ref).is_some_and(|ribbon| ribbon.opens(shown, menu))
    }

    /// Send an action to one of the controls in this installed add-in's ribbon.
    pub fn invoke_ribbon(&self, id: &str, input: crate::RibbonInput, in_table: bool) -> Result<(), String> {
        self.ribbon.as_ref().ok().and_then(Option::as_ref)
            .ok_or("The add-in has no workbook ribbon")?
            .invoke(&self.events, &mut self.session.borrow_mut(), id, input, in_table)
    }

    /// Deliver the closing and uninstall handlers before releasing the workbook, and return what they reported.
    /// Only `Workbook_BeforeClose` can refuse.
    pub fn uninstall(&self) -> Result<Vec<String>, String> {
        let mut session = self.session.borrow_mut();
        if session.notify_before_close() {
            return Err("The add-in cancelled closing".into());
        }
        if session.workbook_events_enabled()
            && let Some(source) = &self.events.book
            && let Err(why) = self.events.automation.with_event_session(&mut session, true, || {
                source.addin_uninstall_model(self.events.max_steps)
            })
        {
            return Ok(vec![format!("Workbook_AddinUninstall: {why}")]);
        }
        Ok(Vec::new())
    }
}

impl Drop for VbaAddin {
    fn drop(&mut self) {
        if let Ok(workbook) = self.events.automation.workbook_identity() {
            self.runtime.detach_workbook(workbook);
        }
    }
}

/// The path VBA reads as `ThisWorkbook.FullName`: Excel's drive or UNC form, never the
/// extended `\\?\` form `canonicalize` gives on Windows, which DAO cannot open (error 3043
/// from an add-in's `OpenDatabase(ThisWorkbook.Path & "\Yahoo.mdb")`).
pub fn excel_path(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\");
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(local) = text.strip_prefix(r"\\?\") {
        local.to_owned()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn excel_path_drops_the_extended_prefix() {
        use std::path::Path;
        assert_eq!(super::excel_path(Path::new(r"\\?\C:\Books\Yahoo.xlam")), r"C:\Books\Yahoo.xlam");
        assert_eq!(super::excel_path(Path::new(r"\\?\UNC\server\share\a.xlam")), r"\\server\share\a.xlam");
        assert_eq!(super::excel_path(Path::new("/books/a.xlam")), r"\books\a.xlam");
    }
}

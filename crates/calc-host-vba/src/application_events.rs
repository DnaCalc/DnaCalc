//! Incoming Application.WithEvents notifications for workbook VBA projects.

use super::WorkbookEvents;
use calc_host::{
    HostSession,
    automation::{ApplicationEvent, ApplicationEventObserver, WorkbookAutomation},
};
use calc_value::{GridArea, ReferenceLike};
use std::rc::Rc;

impl ApplicationEventObserver for WorkbookEvents {
    fn deliver(
        &self,
        origin: &Rc<WorkbookAutomation>,
        session: &mut HostSession,
        event: ApplicationEvent<'_>,
        cancel: &mut bool,
    ) -> Result<(), String> {
        use ApplicationEvent as E;
        let own = origin.workbook_identity().is_ok_and(|workbook| self.automation.workbook_identity() == Ok(workbook));
        if own && !matches!(event, E::NewWorkbook | E::WorkbookOpen) {
            // Told with the workbook's own events (`tell_application`), so that it may wait for the page.
            return Ok(());
        }
        self.tell_application(origin, session, event, cancel)
    }

    fn hears(&self, event: &str) -> bool {
        self.application_events.as_ref().is_some_and(|source| source.is_heard(event))
    }
}

fn name(event: ApplicationEvent<'_>) -> &'static str {
    use ApplicationEvent as E;
    match event {
        E::NewWorkbook => "NewWorkbook",
        E::WorkbookOpen => "WorkbookOpen",
        E::SheetSelectionChange { .. } => "SheetSelectionChange",
        E::SheetChange { .. } => "SheetChange",
        E::SheetCalculate { .. } => "SheetCalculate",
        E::SheetActivation { active: true, .. } => "SheetActivate",
        E::SheetActivation { active: false, .. } => "SheetDeactivate",
        E::SheetBeforeDoubleClick { .. } => "SheetBeforeDoubleClick",
        E::SheetBeforeRightClick { .. } => "SheetBeforeRightClick",
        E::SheetFollowHyperlink { .. } => "SheetFollowHyperlink",
        E::WorkbookNewSheet { .. } => "WorkbookNewSheet",
        E::WorkbookBeforeSave { .. } => "WorkbookBeforeSave",
        E::WorkbookAfterSave { .. } => "WorkbookAfterSave",
        E::WorkbookBeforePrint => "WorkbookBeforePrint",
        E::WorkbookBeforeClose => "WorkbookBeforeClose",
        E::AfterCalculate => "AfterCalculate",
        E::WindowActivation { active: true, .. } => "WindowActivate",
        E::WindowActivation { active: false, .. } => "WindowDeactivate",
        E::WorkbookActivation { active: true } => "WorkbookActivate",
        E::WorkbookActivation { active: false } => "WorkbookDeactivate",
    }
}

impl WorkbookEvents {
    /// Raise an event of the workbook `origin` in this project's `Application` variables. A handler of an event that
    /// can be cancelled reads and sets `cancel`.
    pub(crate) fn tell_application(
        &self,
        origin: &Rc<WorkbookAutomation>,
        session: &mut HostSession,
        event: ApplicationEvent<'_>,
        cancel: &mut bool,
    ) -> Result<(), String> {
        use ApplicationEvent as E;
        let Some(source) = &self.application_events else {
            return Ok(());
        };
        let name = name(event);
        if !source.wants(name) {
            return Ok(());
        }

        let mut raise = |session: &mut HostSession| {
            origin.context_changed(session);
            let (objects, target, flag) = (|| {
                let book = || origin.workbook_object();
                let of_range = |areas: &[GridArea]| {
                    let sheet = areas.first().ok_or(calc_object_model::AutoError::Disconnected)?.sheet();
                    let reference = ReferenceLike::from_areas(areas.to_vec())
                        .map_err(|error| calc_object_model::AutoError::excel(1004, error.to_string()))?;
                    let sheet = origin.worksheet_object(sheet)?;
                    Ok((vec![sheet], Some(origin.acquire_event_range(session, &reference)?), None))
                };
                Ok(match event {
                    E::AfterCalculate => (vec![], None, None),
                    E::NewWorkbook | E::WorkbookOpen | E::WorkbookActivation { .. } | E::WorkbookBeforePrint
                    | E::WorkbookBeforeClose => (vec![book()?], None, None),
                    E::WorkbookBeforeSave { save_as_ui: flag } | E::WorkbookAfterSave { success: flag } => {
                        (vec![book()?], None, Some(flag))
                    }
                    E::SheetFollowHyperlink { at } => {
                        (vec![origin.worksheet_object(at.sheet())?, origin.event_hyperlink(session, at)?], None, None)
                    }
                    E::WorkbookNewSheet { sheet } => (vec![book()?, origin.sheet_object(sheet)?], None, None),
                    E::WindowActivation { window, .. } => {
                        (vec![book()?, origin.workbook_window_object(window)?], None, None)
                    }
                    E::SheetCalculate { sheet } | E::SheetActivation { sheet, .. } => {
                        (vec![origin.sheet_object(sheet)?], None, None)
                    }
                    E::SheetSelectionChange { target, .. } | E::SheetChange { target, .. }
                    | E::SheetBeforeDoubleClick { target } | E::SheetBeforeRightClick { target } => of_range(target)?,
                })
            })()
            .map_err(|error: calc_object_model::AutoError| error.description())?;
            let cancels = matches!(
                event,
                E::SheetBeforeDoubleClick { .. } | E::SheetBeforeRightClick { .. } | E::WorkbookBeforeSave { .. }
                    | E::WorkbookBeforePrint | E::WorkbookBeforeClose
            );
            origin.with_event_session(session, self.file_project, || {
                source.application_event(name, objects, target, flag, cancels.then_some(cancel), self.max_steps)
            })
        };

        // The target belongs to the originating workbook. The project still needs its own
        // session for global Application calls and for members of ThisWorkbook.
        let owner = &self.automation;
        if Rc::ptr_eq(origin, owner) || owner.is_lent() {
            return raise(session);
        }
        let workbook = owner
            .workbook_identity()
            .map_err(|error| error.description())?;
        let own_session = owner
            .runtime()
            .session_of(workbook)
            .ok_or("The VBA event workbook is closed")?;
        let mut own_session = own_session
            .try_borrow_mut()
            .map_err(|_| calc_host::automation::busy().description())?;
        owner.with_event_session(&mut own_session, self.file_project, || raise(session))
    }
}

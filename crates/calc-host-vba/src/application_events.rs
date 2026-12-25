//! Incoming Application.WithEvents notifications for workbook VBA projects.

use super::WorkbookEvents;
use calc_host::{
    HostSession,
    automation::{ApplicationEvent, ApplicationEventObserver, WorkbookAutomation},
};
use calc_value::ReferenceLike;
use std::rc::Rc;

impl ApplicationEventObserver for WorkbookEvents {
    fn deliver(
        &self,
        origin: &Rc<WorkbookAutomation>,
        session: &mut HostSession,
        event: ApplicationEvent<'_>,
    ) -> Result<(), String> {
        let own = origin.workbook_identity().is_ok_and(|workbook| self.automation.workbook_identity() == Ok(workbook));
        if own && !matches!(event, ApplicationEvent::WorkbookOpen) {
            // Told with the workbook's own events (`tell_application`), so that it may wait for the page.
            return Ok(());
        }
        self.tell_application(origin, session, event)
    }
}

impl WorkbookEvents {
    /// Raise an event of the workbook `origin` in this project's `Application` variables.
    pub(crate) fn tell_application(
        &self,
        origin: &Rc<WorkbookAutomation>,
        session: &mut HostSession,
        event: ApplicationEvent<'_>,
    ) -> Result<(), String> {
        let Some(source) = &self.application_events else {
            return Ok(());
        };
        let name = match event {
            ApplicationEvent::WorkbookOpen => "WorkbookOpen",
            ApplicationEvent::SheetSelectionChange { .. } => "SheetSelectionChange",
            ApplicationEvent::WindowActivation { active: true, .. } => "WindowActivate",
            ApplicationEvent::WindowActivation { active: false, .. } => "WindowDeactivate",
            ApplicationEvent::WorkbookActivation { active: true } => "WorkbookActivate",
            ApplicationEvent::WorkbookActivation { active: false } => "WorkbookDeactivate",
        };
        if !source.wants(name) {
            return Ok(());
        }

        let raise = |session: &mut HostSession| {
            origin.context_changed(session);
            match event {
                ApplicationEvent::WorkbookOpen => {
                    let workbook = origin.workbook_object().map_err(|error| error.description())?;
                    origin.with_event_session(session, self.file_project, || {
                        source.workbook_open_object(workbook, self.max_steps)
                    })
                }
                ApplicationEvent::WorkbookActivation { .. } => {
                    let workbook = origin.workbook_object().map_err(|error| error.description())?;
                    origin.with_event_session(session, self.file_project, || source.sheet_event_object(name, workbook, self.max_steps))
                }
                ApplicationEvent::SheetSelectionChange { sheet, target } => {
                    let reference = ReferenceLike::from_areas(target.to_vec())
                        .map_err(|error| error.to_string())?;
                    let sheet = origin
                        .worksheet_object(sheet)
                        .map_err(|error| error.description())?;
                    let range = origin
                        .acquire_event_range(session, &reference)
                        .map_err(|error| error.description())?;
                    origin.with_event_session(session, self.file_project, || {
                        source.sheet_selection_change_object(sheet, range, self.max_steps)
                    })
                }
                ApplicationEvent::WindowActivation { window, .. } => {
                    let workbook = origin.workbook_object().map_err(|error| error.description())?;
                    let window = origin.workbook_window_object(window).map_err(|error| error.description())?;
                    origin.with_event_session(session, self.file_project, || {
                        source.window_event_objects(name, workbook, window, self.max_steps)
                    })
                }
            }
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

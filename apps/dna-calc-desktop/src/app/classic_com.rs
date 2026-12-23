//! COM clients and add-ins reach Classic's workbook (dc-7e5b6, dc-4ov5z): once Classic's page
//! connects, the object model binds to Classic's session in the program's runtime, the provisional
//! workbook the program held until then leaves the runtime, and the COM server is published when
//! the program was started for automation (`--automation`, `-Embedding`). `Application.Quit` then
//! asks about Classic's workbook.
use super::App;
use crate::automation::SessionAccess;
use calc_host::automation::HostRuntime;
use std::rc::Rc;

impl App {
    /// Binds the object model to Classic's workbook, just opened in the program's runtime.
    pub(super) fn bind_classic_automation(&self) {
        if let Err(why) = self.try_bind_classic_automation() {
            eprintln!("dna-calc-desktop: COM for Classic's workbook: {why}");
        }
    }

    fn try_bind_classic_automation(&self) -> Result<(), String> {
        let workbook = self.classic_workbook.get().ok_or("Classic's workbook is not open")?;
        let runtime = HostRuntime::thread_default();
        let session = runtime
            .session_of(workbook)
            .ok_or("the runtime does not hold Classic's workbook")?;
        // The workbook the model was bound to before: the provisional one, or a Classic page loaded earlier.
        let previous = self.automation.borrow().workbook_identity().ok();
        let (model, observer) = {
            let addins = self.addins.try_borrow().map_err(|_| "an add-in is loading")?;
            crate::automation::bind_automation(
                &addins,
                SessionAccess::Session(Rc::downgrade(&session)),
                &runtime,
                workbook,
            )?
        };
        session
            .try_borrow_mut()
            .map_err(|_| "Classic's workbook is busy")?
            .set_workbook_event_observer(Some(observer.clone()));
        let replaced = std::mem::replace(&mut *self.automation.borrow_mut(), model);
        *self.automation_observer.borrow_mut() = observer;
        drop(replaced);
        if let Some(previous) = previous.filter(|previous| *previous != workbook) {
            runtime.release_session(previous);
        }
        drop(self.provisional.replace(None));
        self.classic_seen.replace(None);
        if self.publish_automation.get() {
            let projection = self.addins.try_borrow().map_err(|_| "an add-in is loading")?.projection_handle();
            self.publish_automation.set(false);
            *self.automation_server.borrow_mut() =
                Some(calc_com_host::LocalAutomation::publish(projection)?);
        }
        self.sync_classic_automation();
        self.start_com_addins_when_workbook_ready();
        Ok(())
    }

    /// After each message of Classic's page: when it opened another file or renamed, added or
    /// removed a sheet, the object model and the COM registration follow.
    pub(super) fn sync_classic_automation(&self) {
        let Some(workbook) = self.classic_workbook.get() else {
            return;
        };
        let Some(session) = HostRuntime::thread_default().session_of(workbook) else {
            return;
        };
        let seen = {
            let Ok(held) = session.try_borrow() else {
                return;
            };
            let sheets = held
                .host()
                .sheets()
                .iter()
                .map(|sheet| sheet.name().text().to_string_lossy().to_string())
                .collect::<Vec<_>>();
            (held.host().skin_stamp().workbook, sheets)
        };
        let previous = self.classic_seen.borrow().clone();
        if previous.as_ref() == Some(&seen) {
            return;
        }
        // A file opened in the page replaced the session: the observer goes with the new one.
        if previous.as_ref().is_some_and(|(shown, _)| *shown != seen.0)
            && let Ok(mut held) = session.try_borrow_mut()
        {
            held.set_workbook_event_observer(Some(self.automation_observer.borrow().clone()));
        }
        if let Ok(held) = session.try_borrow() {
            self.automation.borrow().context_changed(&held);
        }
        *self.classic_seen.borrow_mut() = Some(seen);
        self.publish_workbook();
    }

    /// The workbook on show as the COM registration names it: the identity the runtime issued for it
    /// (the object model's) and its file (or name).
    pub(super) fn shown_registration(&self) -> Option<(u64, std::path::PathBuf)> {
        let workbook = self.automation.borrow().workbook_identity().ok()?;
        let file = self.with_shown_host(|host| host.file()).flatten()?;
        Some((workbook, std::path::PathBuf::from(file.location.unwrap_or(file.name))))
    }
}

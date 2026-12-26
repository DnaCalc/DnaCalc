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
        let workbook = self.window().workbook.get().ok_or("Classic's workbook is not open")?;
        let runtime = HostRuntime::thread_default();
        let session = runtime
            .session_of(workbook)
            .ok_or("the runtime does not hold Classic's workbook")?;
        // The workbook the model was bound to before: the provisional one, or a Classic page loaded earlier.
        let previous = self.com.automation.borrow().workbook_identity().ok();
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
        let replaced = std::mem::replace(&mut *self.com.automation.borrow_mut(), model);
        *self.com.observer.borrow_mut() = observer;
        drop(replaced);
        if let Some(previous) = previous.filter(|previous| *previous != workbook) {
            runtime.release_session(previous);
        }
        drop(self.provisional.replace(None));
        self.com.seen.borrow_mut().remove(&workbook);
        if self.com.publish.get() {
            self.publish_automation()?;
        }
        self.sync_classic_automation();
        if self.start_com_addins_when_workbook_ready() {
            self.announce_first_workbook();
        }
        Ok(())
    }

    /// The add-ins that load at the program's start hear of the file it started with, as in Excel,
    /// which tells them nothing of the empty workbook it starts with.
    fn announce_first_workbook(&self) {
        let bound = (self.com.automation.borrow().clone(), self.com.observer.borrow().clone());
        let session = bound.0.workbook_identity().ok().and_then(|id| HostRuntime::thread_default().session_of(id));
        let (Some(session), Ok(addins)) = (session, self.addins.try_borrow()) else { return };
        let Ok(mut session) = session.try_borrow_mut() else { return };
        if session.file_location().is_some() {
            crate::automation::announce_workbook(&addins, &bound, &mut session, true);
        }
    }

    /// Someone makes or opens a workbook. The add-ins hear of it before a call that does so returns.
    pub(super) fn hear_new_workbooks(self: &Rc<Self>) {
        let runtime = HostRuntime::thread_default();
        let app = Rc::downgrade(self);
        runtime.on_workbook_made(Rc::new(move |workbook, by| {
            let Some(app) = app.upgrade() else { return };
            // While an add-in loads, the workbook is bound as one that a person opened.
            let Ok(addins) = app.addins.try_borrow() else { return };
            match crate::automation::hear_new_workbook(&addins, &HostRuntime::thread_default(), workbook, by) {
                Ok(bound) => drop(app.com.kept.borrow_mut().insert(workbook, bound)),
                Err(why) => eprintln!("dna-calc-desktop: COM for a new workbook: {why}"),
            }
        }));
    }

    /// Another of the open workbooks came on show: COM clients and add-ins reach it as the active one. The object model
    /// of the one that left stays, because clients may hold its objects.
    pub(super) fn switch_classic_automation(&self) {
        if let Err(why) = self.try_switch_classic_automation() {
            eprintln!("dna-calc-desktop: COM for the workbook on show: {why}");
        }
    }

    fn try_switch_classic_automation(&self) -> Result<(), String> {
        let workbook = self.window().workbook.get().ok_or("Classic's workbook is not open")?;
        let runtime = HostRuntime::thread_default();
        let session = runtime.session_of(workbook).ok_or("the workbook has closed")?;
        let left = self.com.automation.borrow().workbook_identity().ok();
        if left == Some(workbook) {
            return Ok(());
        }
        let addins = self.addins.try_borrow().map_err(|_| "an add-in is loading")?;
        let held = self.com.kept.borrow_mut().remove(&workbook);
        let (model, observer) = match held {
            Some(held) => {
                crate::automation::attach_automation(&addins, &held.0)?;
                held
            }
            None => {
                let access = SessionAccess::Session(Rc::downgrade(&session));
                let made = crate::automation::bind_automation(&addins, access, &runtime, workbook)?;
                let mut session = session.try_borrow_mut().map_err(|_| "the workbook is busy")?;
                session.set_workbook_event_observer(Some(made.1.clone()));
                crate::automation::announce_workbook(&addins, &made, &mut session, true);
                made
            }
        };
        drop(addins);
        let model = std::mem::replace(&mut *self.com.automation.borrow_mut(), model);
        let observer = std::mem::replace(&mut *self.com.observer.borrow_mut(), observer);
        let mut kept = self.com.kept.borrow_mut();
        if let Some(left) = left {
            kept.insert(left, (model, observer));
        }
        // Those that closed go, outside the borrow: their end may reach the object model.
        let (open, closed): (std::collections::BTreeMap<_, _>, std::collections::BTreeMap<_, _>) =
            std::mem::take(&mut *kept).into_iter().partition(|(id, _)| runtime.session_of(*id).is_some());
        *kept = open;
        drop(kept);
        self.com.seen.borrow_mut().retain(|id, _| runtime.session_of(*id).is_some());
        drop(closed);
        self.com.seen.borrow_mut().remove(&workbook);
        self.sync_classic_automation();
        Ok(())
    }

    /// After each message of a window's page: when it opened another file or renamed, added or removed a sheet, the
    /// object model of its workbook follows, and the COM registration with that of the active one.
    pub(super) fn sync_classic_automation(&self) {
        let Some(workbook) = self.window().workbook.get() else {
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
        let shown = self.com.automation.borrow().workbook_identity().ok() == Some(workbook);
        let bound = if shown {
            Some((self.com.automation.borrow().clone(), self.com.observer.borrow().clone()))
        } else {
            self.com.kept.borrow().get(&workbook).cloned()
        };
        // One that nobody was told of is bound when it becomes the active one.
        let Some(bound) = bound else { return };
        let previous = self.com.seen.borrow().get(&workbook).cloned();
        if previous.as_ref() == Some(&seen) {
            return;
        }
        // A file opened in the page replaced the session: the observer goes with the new one.
        if previous.as_ref().is_some_and(|(shown, _)| *shown != seen.0)
            && let Ok(mut held) = session.try_borrow_mut()
        {
            held.set_workbook_event_observer(Some(bound.1.clone()));
            if let Ok(addins) = self.addins.try_borrow() {
                bound.0.context_changed(&held);
                let active = HostRuntime::thread_default().active_workbook() == Some(workbook);
                crate::automation::announce_workbook(&addins, &bound, &mut held, active);
            }
        }
        if let Ok(held) = session.try_borrow() {
            bound.0.context_changed(&held);
        }
        self.com.seen.borrow_mut().insert(workbook, seen);
        if shown {
            self.publish_workbook();
        }
    }

    /// The workbook on show as the COM registration names it: the identity the runtime issued for it
    /// (the object model's) and its file (or name).
    pub(super) fn shown_registration(&self) -> Option<(u64, std::path::PathBuf)> {
        let workbook = self.com.automation.borrow().workbook_identity().ok()?;
        let file = self.with_shown_host(|host| host.file()).flatten()?;
        Some((workbook, std::path::PathBuf::from(file.location.unwrap_or(file.name))))
    }
}

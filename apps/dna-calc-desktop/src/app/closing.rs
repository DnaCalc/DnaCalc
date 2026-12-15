//! Closing the window, or `Application.Quit`, with a changed workbook (dc-dac89, dc-4ov5z): as in
//! Excel, `Workbook_BeforeClose` runs first, then the person is asked Save, Don't Save or Cancel,
//! and Save writes the file first (asking where when the workbook has none). An unchanged workbook
//! closes at once. The question is the program's, never the page's: a page that has stopped
//! answering cannot keep the window open.
use super::App;
use super::files::TITLE;
use crate::carrier::CloseStep;
use calc_platform_desktop::dialogs::{self, Buttons, Pressed};

impl App {
    /// Whether the window may close (its `WM_CLOSE`): `false` keeps it open.
    pub(super) fn may_close(&self) -> bool {
        self.request_close(true)
    }

    /// `Application.Quit` (dc-4ov5z): with `DisplayAlerts` on, the same question as closing the window,
    /// whose Cancel keeps the program running; with it off, the changes are discarded unasked, as
    /// Excel's `Quit` does.
    pub(super) fn may_quit(&self) -> bool {
        self.request_close(calc_host::automation::HostRuntime::thread_default().display_alerts())
    }

    fn request_close(&self, ask: bool) -> bool {
        let step = {
            let Ok(mut carrier) = self.skin.try_borrow_mut() else { return false };
            carrier.request_close(ask, std::time::Instant::now())
        };
        match step {
            CloseStep::Confirm => self.closes(ask),
            CloseStep::Wait(ticket) => {
                self.post(&format!("desktop:close:{ticket}"), None);
                false
            }
            // A second explicit Close after an unresponsive page must still
            // offer a way out. Never silently save a partially applied command.
            CloseStep::Unresponsive => {
                let proceed = !ask || dialogs::message(
                    self.frame,
                    TITLE,
                    "Classic has not confirmed the last commands. Close without saving your changes?",
                    Buttons::YesNo,
                    true,
                ) == Pressed::Yes;
                proceed && self.closes(false)
            }
        }
    }

    pub(super) fn finish_pending_close(&self) -> bool {
        let ready = self.skin.borrow_mut().take_ready_close();
        ready.is_some_and(|ask| self.closes(ask))
    }

    /// Whether a COM-started program nobody made visible should end now, its last client having
    /// let go (dc-4ov5z). Excel documents that when `UserControl` is False "Microsoft Excel quits
    /// when the last object in the session is released". Nobody can be asked: changes are
    /// discarded, after `Workbook_BeforeClose`, whose Cancel keeps it running for the next client.
    pub(super) fn nobody_left(&self) -> bool {
        let (held, ever) = calc_com_host::external_clients();
        if held > 0 || ever == self.clients_answered.get() {
            return false;
        }
        self.clients_answered.set(ever);
        !crate::automation::user_control(self.window) && self.closes(false)
    }

    /// Raises `Workbook_BeforeClose`, whose Cancel keeps the workbook open, then (when `ask`) asks
    /// about a changed workbook, as Excel does in that order.
    fn closes(&self, ask: bool) -> bool {
        if !self.confirm_close(ask) {
            return false;
        }
        if let Some(session) = &self.journal
            && let Err(why) = session.closed()
        {
            eprintln!("dna-calc-desktop: could not record the clean close: {why}");
        }
        true
    }

    fn confirm_close(&self, ask: bool) -> bool {
        if self.before_close_cancelled() == Some(true) {
            self.flush_events();
            return false;
        }
        if !ask {
            return true;
        }
        let Some(file) = self.shown_file() else {
            return dialogs::message(
                self.frame,
                TITLE,
                "DNA Calc is busy: a calculation or a macro is still running.\n\nClose without saving your changes?",
                Buttons::YesNo,
                true,
            ) == Pressed::Yes;
        };
        if !file.unsaved {
            return true;
        }
        match dialogs::message(
            self.frame,
            TITLE,
            &format!("Want to save your changes to '{}'?", file.title),
            Buttons::SaveDontSaveCancel,
            false,
        ) {
            // A cancelled Save As, a save a BeforeSave handler cancelled and a failed write keep it open.
            Pressed::Yes => match self.save_shown(false) {
                Ok(saved) => saved,
                Err(why) => {
                    self.tell(&format!("The workbook was not saved: {why}"));
                    false
                }
            },
            Pressed::No => true,
            Pressed::Ok | Pressed::Cancel => false,
        }
    }

    /// Raises `Workbook_BeforeClose` in the workbook on show: whether a handler set Cancel, or `None`
    /// while the workbook is busy (the question that follows then says so).
    fn before_close_cancelled(&self) -> Option<bool> {
        let skin = self.skin.try_borrow().ok()?;
        if let Some(primary) = skin.primary() {
            let host = primary.host();
            host.file()?;
            return Some(host.with_session(calc_skin::SelectionCause::Open, |session| {
                session.notify_before_close()
            }));
        }
        drop(skin);
        let mut server = self.server.try_borrow_mut().ok()?;
        if server.book().shared_session().try_borrow_mut().is_err() {
            return None;
        }
        Some(server.book_mut().with_automation_session(|session| session.notify_before_close()))
    }
}

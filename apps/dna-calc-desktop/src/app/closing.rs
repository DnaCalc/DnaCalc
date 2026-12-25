//! Closing the window, or `Application.Quit`, with a changed workbook (dc-dac89, dc-4ov5z): as in
//! Excel, `Workbook_BeforeClose` runs first, then the person is asked Save, Don't Save or Cancel,
//! and Save writes the file first (asking where when the workbook has none). An unchanged workbook
//! closes at once. The question is the program's, never the page's: a page that has stopped
//! answering cannot keep the window open.
use super::App;
use super::files::{ShownFile, TITLE};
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

    /// Raises `Workbook_BeforeClose`, whose Cancel keeps the workbook open, then (when `ask`) asks
    /// about a changed workbook, as Excel does in that order.
    pub(super) fn closes(&self, ask: bool) -> bool {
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

    /// File, Close with several workbooks open: the one on show closes, after its `Workbook_BeforeClose` and the question
    /// about its changes, and the one that was active before it comes on show.
    pub(super) fn close_shown(&self) -> Result<(), String> {
        if self.before_close_cancelled() == Some(true) {
            self.post_primary_packets();
            return Ok(());
        }
        let file = self.shown_file().ok_or_else(super::files::busy)?;
        if !self.keeps_or_drops(&file, || self.save_shown(false)) {
            return Ok(());
        }
        self.with_shown_host(|host| host.close_shown_workbook())
            .ok_or_else(super::files::busy)?
            .map_err(|why| match why {
                calc_skin::Refusal::Invalid { reason } => reason,
                why => format!("{why:?}"),
            })?;
        self.follow_shown_workbook();
        self.post_primary_packets();
        Ok(())
    }

    fn confirm_close(&self, ask: bool) -> bool {
        if self.before_close_cancelled() == Some(true) {
            self.post_primary_packets();
            return false;
        }
        if !ask {
            return self.others_close(false);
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
        self.keeps_or_drops(&file, || self.save_shown(false)) && self.others_close(true)
    }

    /// Closes the workbooks that are open beside the one on show: each has its `Workbook_BeforeClose`, and then (when
    /// `ask`) the question about its changes.
    fn others_close(&self, ask: bool) -> bool {
        let others = self.with_shown_host(|host| host.other_files()).unwrap_or_default();
        others.into_iter().all(|(id, file)| {
            if self.with_shown_host(|host| host.before_other_closes(id)) == Some(true) {
                return false;
            }
            if !ask {
                return true;
            }
            // A BeforeClose handler may have saved it, or changed it.
            let now = self.with_shown_host(|host| host.other_files()).unwrap_or_default();
            let file = ShownFile::from(now.into_iter().find(|(other, _)| *other == id).map_or(file, |(_, file)| file));
            self.keeps_or_drops(&file, || self.save_other(id, &file))
        })
    }

    /// Save, Don't Save or Cancel, for a workbook that has changed: whether it may close.
    fn keeps_or_drops(&self, file: &ShownFile, save: impl FnOnce() -> Result<bool, String>) -> bool {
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
            Pressed::Yes => match save() {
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
        self.with_shown_host(|host| {
            host.file()?;
            Some(host.with_session(calc_skin::SelectionCause::Open, |session| session.notify_before_close()))
        })
        .flatten()
    }
}

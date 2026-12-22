//! A macro paused at a prompt (HOST_LAYERS 5.8, dc-3uddm).
//!
//! The run yields to the owner's loop: its VBA frames, its undo checkpoint and its budget stay in [`State`], no
//! loan is held, and the prompt is a surface on the page that asked for the run. The answer continues the same run
//! once. The reply to the original request is queued when the run ends.

use crate::{Connection, State};
use calc_host::{HostSession, MacroHistory};
use calc_host::automation::PausableMacro;
use calc_host_vba::{DialogHelp, DialogQuestion, DialogReply, MacroProgress, PausedMacro, WorkbookEvents};
use calc_skin::grid::{Area, Sheet};
use calc_skin::{
    Envelope, HelpTopic, MacroRun, Message, MsgBoxButtons, MsgBoxIcon, Packet, Prompt, PromptPosition, PromptValue,
    Refusal, SelectionCause, Service, ServiceJob, ServiceOutcome, Stamp, SurfaceAnswer, SurfaceBody, SurfaceEnd, SurfaceOwner, ViewRequest,
    WorkbookReply, WorkbookRequest,
};
use crate::surfaces::{SurfaceOutcome, SurfaceSpec};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// What a run that can pause keeps from its start to its end.
pub(crate) struct MacroStart {
    pub state: Weak<RefCell<State>>,
    pub connection: u64,
    pub request: u64,
    pub project: Rc<WorkbookEvents>,
    /// The name of the run and of its procedure in the workbook's history.
    pub run: String,
    pub procedure: String,
    pub history: Option<MacroHistory>,
    pub application: PausableMacro,
    /// Whether the open prompt is `Application.InputBox`.
    pub application_input: bool,
    /// The workbook as it was at the open question.
    pub asked_at: Stamp,
}

pub(crate) struct WaitingMacro {
    start: MacroStart,
    paused: PausedMacro,
}

/// The end of a run that paused, for the connection that asked for it.
pub(crate) struct MacroResult {
    connection: u64,
    request: u64,
    result: Result<MacroRun, Refusal>,
    views: Vec<ViewRequest>,
}

fn help(topic: Option<DialogHelp>) -> Option<HelpTopic> {
    topic.map(|DialogHelp { file, context }| HelpTopic { file, context: u32::try_from(context).unwrap_or(0) })
}

/// The prompt as the page shows it. VBA sums the buttons, the icon and the default button (Microsoft Learn, MsgBox
/// function).
fn body(question: DialogQuestion, stamp: Stamp) -> SurfaceBody {
    // One service runs at a time, and its surface tells one job from the next.
    let job = ServiceJob { id: 0, stamp };
    let prompt = match question {
        DialogQuestion::FitContents { area, rows } => {
            return SurfaceBody::Service(Service::FitContents { job, area: Area::of(area), rows });
        }
        DialogQuestion::PrintWorksheet { sheet, preview } => {
            return SurfaceBody::Service(Service::PrintSheet { job, sheet: Sheet::of(sheet), preview });
        }
        DialogQuestion::MsgBox { prompt, title, buttons, help: topic } => Prompt::MsgBox {
            title,
            text: prompt,
            buttons: match buttons & 0xf {
                1 => MsgBoxButtons::OkCancel,
                2 => MsgBoxButtons::AbortRetryIgnore,
                3 => MsgBoxButtons::YesNoCancel,
                4 => MsgBoxButtons::YesNo,
                5 => MsgBoxButtons::RetryCancel,
                _ => MsgBoxButtons::Ok,
            },
            icon: match buttons & 0x70 {
                0x10 => Some(MsgBoxIcon::Critical),
                0x20 => Some(MsgBoxIcon::Question),
                0x30 => Some(MsgBoxIcon::Exclamation),
                0x40 => Some(MsgBoxIcon::Information),
                _ => None,
            },
            default_button: ((buttons & 0x300) >> 8) as u8 + 1,
            help: help(topic),
        },
        DialogQuestion::InputBox { prompt, title, default, position, help: topic } => Prompt::InputBox {
            title,
            prompt,
            default,
            position: position.map(|(left, top)| PromptPosition { left, top }),
            help: help(topic),
        },
        DialogQuestion::ApplicationInput { prompt, title, default, position, help: topic, type_mask } => {
            Prompt::ApplicationInput {
                title,
                prompt,
                default: default.map(PromptValue::Text),
                position: position.map(|(left, top)| PromptPosition { left, top }),
                help: help(topic),
                type_mask,
            }
        }
    };
    SurfaceBody::Prompt(prompt)
}

fn reply(session: &HostSession, start: &MacroStart, answer: SurfaceAnswer) -> DialogReply {
    let application = start.application_input;
    match answer {
        // Sizes measured for another state of the workbook are no answer.
        SurfaceAnswer::Service(ServiceOutcome::Fitted { sizes })
            if start.asked_at.model == session.host().skin_stamp().model => DialogReply::Sizes(sizes),
        SurfaceAnswer::Service(ServiceOutcome::Printed { .. } | ServiceOutcome::Previewed { .. }) => DialogReply::Printed,
        SurfaceAnswer::Service(ServiceOutcome::Cancelled) => DialogReply::Cancelled,
        SurfaceAnswer::Value(value) if application => crate::application_input::reply(session, value),
        SurfaceAnswer::Button(button) => DialogReply::Button(button),
        SurfaceAnswer::Value(PromptValue::Text(text)) => DialogReply::Text(text),
        SurfaceAnswer::Cancelled => DialogReply::Cancelled,
        _ => DialogReply::Unavailable,
    }
}

impl State {
    /// Take the run as far as it goes: to a prompt the page now shows (`None`) or to its end.
    pub(crate) fn advance_macro(
        &mut self,
        mut start: MacroStart,
        mut progress: MacroProgress,
        before: Stamp,
    ) -> Option<(MacroRun, Vec<ViewRequest>)> {
        loop {
            match progress {
                MacroProgress::Finished(record, views) => {
                    self.end_macro_history(&mut start);
                    return Some((self.macro_receipt(&start.project, record, before), views));
                }
                MacroProgress::Waiting(question, paused) => {
                    start.application_input = matches!(question, DialogQuestion::ApplicationInput { .. });
                    start.asked_at = self.stamp();
                    let state = start.state.clone();
                    let spec = SurfaceSpec {
                        connection: Some(start.connection),
                        parent: None,
                        owner: SurfaceOwner::Macro { procedure: paused.procedure() },
                        modal: true,
                        body: body(question, start.asked_at),
                    };
                    let opened = self.open_surface(spec, Box::new(move |outcome| resume(&state, outcome)));
                    if opened.is_ok() {
                        // The page shows what the run has done so far, as Excel's window does behind the dialog.
                        self.record_macro_changes(before, &paused.procedure());
                        start.application.set_waiting(true);
                        self.waiting_macro = Some(WaitingMacro { start, paused });
                        return None;
                    }
                    progress = paused.answer(&mut self.session_mut(), DialogReply::Unavailable);
                }
            }
        }
    }

    fn end_macro_history(&mut self, start: &mut MacroStart) {
        if let Some(history) = start.history.take() {
            self.session_mut().end_macro_history(history, start.run.clone(), &start.procedure);
        }
    }

    /// Bring what the page is told up to what a macro has done since `before`.
    pub(crate) fn record_macro_changes(&mut self, before: Stamp, procedure: &str) {
        if self.selection_moved() {
            self.update_selection(SelectionCause::Macro { procedure: procedure.to_owned() });
        }
        self.record_touch(before, None, Vec::new());
        self.record_calculation(before, None);
    }

    pub(crate) fn has_macro_result(&self, connection: u64) -> bool {
        self.macro_results.iter().any(|done| done.connection == connection)
    }
}

/// The prompt was answered, or ended without an answer: nobody can continue the run then, so it is given up.
fn resume(state: &Weak<RefCell<State>>, outcome: SurfaceOutcome) {
    let Some(state) = state.upgrade() else { return };
    let mut state = state.borrow_mut();
    let Some(WaitingMacro { mut start, paused }) = state.waiting_macro.take() else { return };
    start.application.set_waiting(false);
    let (connection, request) = (start.connection, start.request);
    let before = state.stamp();
    let (result, views) = match outcome {
        SurfaceOutcome::Answered(answer) => {
            let reply = reply(&state.session(), &start, answer);
            let progress = paused.answer(&mut state.session_mut(), reply);
            match state.advance_macro(start, progress, before) {
                Some((run, views)) => (Ok(run), views),
                None => return,
            }
        }
        SurfaceOutcome::Ended(reason) => {
            let procedure = paused.procedure();
            drop(paused);
            state.end_macro_history(&mut start);
            state.record_macro_changes(before, &procedure);
            if reason == SurfaceEnd::Disconnected {
                return;
            }
            (Err(Refusal::Excel { reason: format!("{procedure} was stopped at its prompt.") }), Vec::new())
        }
    };
    state.macro_results.push(MacroResult { connection, request, result, views });
}

impl Connection {
    /// Whether `message` may pass while a macro waits at a prompt: its answer, and what only looks.
    pub(crate) fn passes_waiting_macro(message: &Message) -> bool {
        use WorkbookRequest as R;
        matches!(message, Message::WorkbookRequest(
            R::Hello { .. } | R::AnswerSurface { .. } | R::SurfaceInput { .. } | R::Ask { .. } | R::Watch { .. }
                | R::Unwatch(_) | R::AcknowledgeTiles { .. } | R::ResetTiles | R::ReportScroll { .. }
                | R::AskScroll { .. } | R::FormulaQuery(_)
        ))
    }

    pub(crate) fn macro_waits() -> Refusal {
        Refusal::Excel { reason: "A macro is waiting for an answer. Answer its message first.".into() }
    }

    /// The replies to the runs that paused and have ended since.
    pub(crate) fn macro_replies(&self, state: &mut State) -> Vec<Packet> {
        let (done, rest) = std::mem::take(&mut state.macro_results)
            .into_iter()
            .partition(|done: &MacroResult| done.connection == self.id);
        state.macro_results = rest;
        done.into_iter()
            .map(|MacroResult { request, result, views, .. }| {
                let mut local = self.local.borrow_mut();
                local.macro_ended = true;
                local.macro_views.extend(views);
                let message = match result {
                    Ok(run) => Message::WorkbookReply(WorkbookReply::MacroRun(run)),
                    Err(reason) => Message::Failure(reason),
                };
                Packet { envelope: Envelope::new(request, message), bytes: None }
            })
            .collect()
    }
}

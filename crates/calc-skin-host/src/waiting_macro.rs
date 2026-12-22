//! A macro paused at a prompt (HOST_LAYERS 5.8, dc-3uddm).
//!
//! The run yields to the owner's loop: its VBA frames, its undo checkpoint and its budget stay in [`State`], no
//! loan is held, and the prompt is a surface on the page that asked for the run. The answer continues the same run
//! once. The reply to the original request is queued when the run ends.
//!
//! `Application.Wait` parks the run too (dc-hgdyh). Nobody is asked: the carrier's clock tick takes the run on.
//!
//! What a page did not ask to run waits the same way (dc-z412h): the handler of an event its edit raised, and a
//! macro the application started. Nobody gets a reply for those, so their prompt is the only thing sent.

use crate::{Connection, State};
use calc_host::{HostSession, MacroHistory};
use calc_host::automation::{HostRuntime, PausableMacro, seconds_until};
use calc_host_vba::{DialogHelp, DialogQuestion, DialogReply, MacroProgress, PausedMacro, PausedPrompt, WorkbookEvents};
use calc_object_model::{FileDialog, FileType};
use calc_skin::grid::{Area, Sheet};
use calc_skin::{
    Alert, AlertChoice, Envelope, FileFilter, FileKind, FilePrompt, HelpTopic, MacroRun, Message, MsgBoxButtons, MsgBoxIcon, Packet, Prompt, PromptPosition, PromptValue,
    Refusal, SelectionCause, Service, ServiceJob, ServiceOutcome, Stamp, SurfaceAnswer, SurfaceBody, SurfaceEnd, SurfaceOwner, ViewRequest,
    WorkbookReply, WorkbookRequest,
};
use crate::surfaces::{SurfaceOutcome, SurfaceSpec};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// What a parked run waited for.
enum Came {
    Surface(SurfaceOutcome),
    Time,
}

/// What a run that can pause keeps from its start to its end.
pub(crate) struct MacroStart {
    pub state: Weak<RefCell<State>>,
    /// The connection its prompts go to; without one, or when it is gone, the first person's.
    pub connection: Option<u64>,
    /// The request its end answers.
    pub request: Option<u64>,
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
    paused: Paused,
    /// The local time it goes on at (a 1900-system serial), when it waits for that and not for an answer.
    until: Option<f64>,
}

enum Paused {
    Asked(PausedMacro),
    Started(PausedPrompt),
}

impl Paused {
    fn procedure(&self) -> String {
        match self {
            Self::Asked(paused) => paused.procedure(),
            Self::Started(paused) => paused.procedure(),
        }
    }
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

/// The choice of an alert that goes on.
const GO_ON: i32 = 1;

/// The prompt as the page shows it. VBA sums the buttons, the icon and the default button (Microsoft Learn, MsgBox
/// function).
fn body(question: DialogQuestion, stamp: Stamp) -> SurfaceBody {
    // One service runs at a time, and its surface tells one job from the next.
    let job = ServiceJob { id: 0, stamp };
    let prompt = match question {
        DialogQuestion::Until { .. } => unreachable!("the clock answers, not a page"),
        DialogQuestion::FitContents { area, rows } => {
            return SurfaceBody::Service(Service::FitContents { job, area: Area::of(area), rows });
        }
        DialogQuestion::PrintWorksheet { sheet, preview } => {
            return SurfaceBody::Service(Service::PrintSheet { job, sheet: Sheet::of(sheet), preview });
        }
        DialogQuestion::Files(FileDialog { save, title, types, type_index, suggested, multi_select }) => {
            return SurfaceBody::FilePrompt(FilePrompt {
                kind: if save { FileKind::SaveAs } else { FileKind::Open },
                filters: types.into_iter().map(|FileType { label, patterns }| FileFilter { label, patterns }).collect(),
                filter_index: type_index,
                suggested_name: suggested,
                multi_select,
                title,
            });
        }
        DialogQuestion::Confirm { text, accept, reason } => {
            let choice = |code, label: String| AlertChoice { code, label };
            return SurfaceBody::Alert(Alert {
                text,
                choices: vec![choice(GO_ON, accept), choice(2, "Cancel".into())],
                default: GO_ON,
                reason: reason.into(),
            });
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
        SurfaceAnswer::Choice(GO_ON) => DialogReply::Confirmed,
        SurfaceAnswer::Cancelled | SurfaceAnswer::Choice(_) => DialogReply::Cancelled,
        _ => DialogReply::Unavailable,
    }
}

impl State {
    fn reply(&mut self, start: &MacroStart, answer: SurfaceAnswer) -> DialogReply {
        match answer {
            SurfaceAnswer::Files(_) => self.grant_files(),
            answer => reply(&self.session(), start, answer),
        }
    }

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
                    match self.ask(start, question, Paused::Asked(paused), before) {
                        None => return None,
                        Some((unasked, Paused::Asked(paused))) => {
                            start = unasked;
                            progress = paused.answer(&mut self.session_mut(), DialogReply::Unavailable);
                        }
                        Some((_, Paused::Started(_))) => unreachable!("the run that was asked for"),
                    }
                }
            }
        }
    }

    /// Show the page the question `paused` waits at. The run comes back when no page can answer it.
    fn ask(
        &mut self,
        mut start: MacroStart,
        question: DialogQuestion,
        paused: Paused,
        before: Stamp,
    ) -> Option<(MacroStart, Paused)> {
        let mut question = question;
        if let DialogQuestion::Until { time } = question {
            // Without a clock no tick would ever take the run on.
            if local_time(&self.runtime).is_none() {
                return Some((start, paused));
            }
            self.park(start, paused, Some(time), before);
            return None;
        }
        if let DialogQuestion::Files(FileDialog { save: true, suggested: suggested @ None, .. }) = &mut question {
            *suggested = self.session().host().model().definitions().workbook_name().map(str::to_owned);
        }
        start.application_input = matches!(question, DialogQuestion::ApplicationInput { .. });
        start.asked_at = self.stamp();
        let state = start.state.clone();
        let procedure = paused.procedure();
        let spec = SurfaceSpec {
            connection: start.connection,
            parent: None,
            owner: SurfaceOwner::Macro { procedure: procedure.clone() },
            modal: true,
            body: body(question, start.asked_at),
        };
        if self.open_surface(spec, Box::new(move |outcome| resume(&state, outcome))).is_err() {
            return Some((start, paused));
        }
        self.park(start, paused, None, before);
        None
    }

    /// Keep the run until its answer or its time comes. The page shows what the run has done so far, as Excel's
    /// window does behind a dialog.
    fn park(&mut self, start: MacroStart, paused: Paused, until: Option<f64>, before: Stamp) {
        self.record_macro_changes(before, &paused.procedure());
        start.application.set_waiting(true);
        self.waiting_macro = Some(WaitingMacro { start, paused, until });
    }

    /// The client on `connection` is gone. A run that waits for a time needs nobody, so it goes on, and its end is
    /// told to nobody; a run at a prompt ends with the prompt.
    pub(crate) fn client_left(&mut self, connection: u64) {
        if let Some(waiting) = &mut self.waiting_macro
            && waiting.until.is_some()
            && waiting.start.connection == Some(connection)
        {
            waiting.start.connection = None;
            waiting.start.request = None;
        }
    }

    /// Go on with a run that was parked, with the answer or without one: nobody can continue it then, so it is
    /// given up.
    fn go_on(&mut self, waiting: WaitingMacro, came: Came) {
        let WaitingMacro { mut start, paused, .. } = waiting;
        start.application.set_waiting(false);
        let before = self.stamp();
        let reply = match came {
            Came::Time => Ok(DialogReply::TimeReached),
            Came::Surface(SurfaceOutcome::Answered(answer)) => Ok(self.reply(&start, answer)),
            Came::Surface(SurfaceOutcome::Ended(reason)) => Err(reason),
        };
        let paused = match paused {
            Paused::Asked(paused) => paused,
            started => {
                if let Ok(reply) = reply {
                    let waiting = self.answer_started(started, reply);
                    self.advance_started(start, waiting, before);
                } else {
                    drop(started);
                    self.session_mut().abandon_events();
                    self.end_started(start, before);
                }
                return;
            }
        };
        let asker = start.connection.zip(start.request);
        let (result, views) = match reply {
            Ok(reply) => {
                let progress = paused.answer(&mut self.session_mut(), reply);
                match self.advance_macro(start, progress, before) {
                    Some((run, views)) => (Ok(run), views),
                    None => return,
                }
            }
            Err(reason) => {
                let procedure = paused.procedure();
                drop(paused);
                self.session_mut().abandon_events();
                self.end_macro_history(&mut start);
                self.record_macro_changes(before, &procedure);
                if reason == SurfaceEnd::Disconnected {
                    return;
                }
                (Err(Refusal::Excel { reason: format!("{procedure} was stopped at its prompt.") }), Vec::new())
            }
        };
        if let Some((connection, request)) = asker {
            self.macro_results.push(MacroResult { connection, request, result, views });
        }
    }

    /// Take the code nobody on a page asked to run as far as it goes: to a prompt the page now shows, or to its end.
    fn advance_started(
        &mut self,
        mut start: MacroStart,
        mut waiting: Option<(DialogQuestion, PausedPrompt)>,
        before: Stamp,
    ) {
        while let Some((question, paused)) = waiting.take() {
            match self.ask(start, question, Paused::Started(paused), before) {
                None => return,
                Some((unasked, paused)) => {
                    start = unasked;
                    waiting = self.answer_started(paused, DialogReply::Unavailable);
                }
            }
        }
        self.end_started(start, before);
    }

    fn answer_started(&mut self, paused: Paused, reply: DialogReply) -> Option<(DialogQuestion, PausedPrompt)> {
        let Paused::Started(paused) = paused else { unreachable!("code nobody asked for") };
        let mut session = self.session_mut();
        let (waiting, failed) = paused.answer(&mut session, reply);
        if let Some(reason) = failed {
            session.record_scheduled_macro_failure(reason);
        }
        waiting
    }

    fn end_started(&mut self, mut start: MacroStart, before: Stamp) {
        self.end_macro_history(&mut start);
        self.session_mut().set_screen_updating(true);
        if std::mem::take(&mut self.macros.recalculate) {
            self.session_mut().dispatch(calc_host::SkinIntent::Recalculate);
        }
        self.record_macro_changes(before, &start.procedure);
    }

    fn end_macro_history(&mut self, start: &mut MacroStart) {
        if let Some(history) = start.history.take() {
            self.session_mut().end_macro_history(history, start.run.clone(), &start.procedure);
        }
    }

    /// Bring what the page is told up to what a macro has done since `before`.
    pub(crate) fn record_macro_changes(&mut self, before: Stamp, procedure: &str) {
        self.collect_written_files();
        if self.selection_moved() {
            self.update_selection(SelectionCause::Macro { procedure: procedure.to_owned() });
        }
        self.record_touch(before, None, Vec::new());
        self.record_calculation(before, None);
    }

    /// Why nothing changes the workbook now.
    pub(crate) fn macro_waits(&self) -> Refusal {
        let reason = match self.waiting_macro.as_ref().and_then(|waiting| waiting.until) {
            Some(until) => {
                let second = (until * 86_400.0).round() as i64 % 86_400;
                let (hour, minute, second) = (second / 3600, second / 60 % 60, second % 60);
                format!("A macro is waiting until {hour}:{minute:02}:{second:02}. Change the workbook when it has ended.")
            }
            None => "A macro is waiting for an answer. Answer its message first.".into(),
        };
        Refusal::Excel { reason }
    }

    pub(crate) fn has_macro_result(&self, connection: u64) -> bool {
        self.macro_results.iter().any(|done| done.connection == connection)
    }
}

/// The prompt was answered, or ended without an answer.
fn resume(state: &Weak<RefCell<State>>, outcome: SurfaceOutcome) {
    let Some(state) = state.upgrade() else { return };
    let mut state = state.borrow_mut();
    let Some(waiting) = state.waiting_macro.take() else { return };
    state.go_on(waiting, Came::Surface(outcome));
}

/// The clock the wait was measured with: the application's, or the machine's where it was given none (the desktop).
fn local_time(runtime: &HostRuntime) -> Option<f64> {
    #[cfg(not(target_arch = "wasm32"))]
    return runtime.local_time().or_else(calc_host_vba::files::native_vba_clock());
    #[cfg(target_arch = "wasm32")]
    runtime.local_time()
}

/// Take a run on whose `Application.Wait` is over. Whether there was one.
pub(crate) fn resume_due(host: &Rc<RefCell<State>>) -> bool {
    let Ok(mut state) = host.try_borrow_mut() else { return false };
    let State { waiting_macro, runtime, .. } = &mut *state;
    let due = |waiting: &mut WaitingMacro| {
        waiting.until.zip(local_time(runtime)).is_some_and(|(until, now)| seconds_until(until, now) <= 0.0)
    };
    let Some(waiting) = waiting_macro.take_if(due) else { return false };
    state.go_on(waiting, Came::Time);
    true
}

/// Show the prompt that an event or a macro the application started waits at, if there is one. `connection` is the
/// page whose request led to it.
pub(crate) fn show_started(host: &Rc<RefCell<State>>, connection: Option<u64>) {
    let Ok(mut state) = host.try_borrow_mut() else { return };
    let Some(project) = state.macros.project.clone() else { return };
    let Some((question, paused)) = project.take_prompt() else { return };
    let before = state.stamp();
    let procedure = paused.procedure();
    let start = MacroStart {
        state: Rc::downgrade(host),
        connection: connection.filter(|connection| state.surfaces.listens(*connection)),
        request: None,
        project,
        run: procedure.clone(),
        procedure,
        history: state.session_mut().begin_macro_history(),
        application: state.runtime.begin_pausable_macro(),
        application_input: false,
        asked_at: before,
    };
    state.advance_started(start, Some((question, paused)), before);
}

impl Connection {
    /// Whether `message` may pass while a macro waits at a prompt: its answer, and what only looks.
    pub(crate) fn passes_waiting_macro(message: &Message) -> bool {
        use WorkbookRequest as R;
        matches!(message, Message::WorkbookRequest(
            R::Hello { .. } | R::AnswerSurface { .. } | R::GrantFile { .. } | R::SurfaceInput { .. } | R::Ask { .. } | R::Watch { .. }
                | R::Unwatch(_) | R::AcknowledgeTiles { .. } | R::ResetTiles | R::ReportScroll { .. }
                | R::AskScroll { .. } | R::FormulaQuery(_)
        ))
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

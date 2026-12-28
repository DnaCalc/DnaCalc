//! A macro paused at a prompt (HOST_LAYERS 5.8, dc-3uddm).
//!
//! The run yields to the owner's loop: its VBA frames, its undo checkpoint and its budget stay in [`State`], no
//! loan is held, and the prompt is a surface on the page that asked for the run. The answer continues the same run
//! once. The reply to the original request is queued when the run ends.
//!
//! `Application.Wait` parks the run too (dc-hgdyh). Nobody is asked: the carrier's clock tick takes the run on. While
//! the wait is a long one, a box on the page says until when, and stops the run if the person wants that.
//!
//! A modal UserForm in a browser's worker parks the run between two inputs of the person: the form's window
//! brings them, and [`SkinHost::form_input_came`](crate::SkinHost::form_input_came) takes the run on.
//!
//! A run also pauses after each slice of its steps, and the carrier's next turn takes it on. A long one shows a box
//! that stops it (dc-jpzps).
//!
//! The file dialogs of a program that has its own ([`SkinHost::wanted_files`](crate::SkinHost::wanted_files)) are no
//! prompt on a page either: the run waits for [`SkinHost::choose_files`](crate::SkinHost::choose_files).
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
    Refusal, SelectionCause, Service, ServiceJob, ServiceOutcome, Stamp, SurfaceAnswer, SurfaceBody, SurfaceEnd, SurfaceId, SurfaceOwner, ViewRequest,
    WorkbookReply, WorkbookRequest,
};
use crate::surfaces::{SurfaceOutcome, SurfaceSpec};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// What a parked run waited for.
enum Came {
    Surface(SurfaceOutcome),
    Time,
    FormInput,
    /// What the person chose in the program's own dialog; `None` when they cancelled it.
    Files(Option<Vec<String>>),
    Turn,
    /// The person stopped the wait or the run.
    Stop,
}

/// The slices of a run.
#[derive(Default)]
pub(crate) struct Turns {
    taken: u32,
    /// The local time of its first slice.
    since: Option<f64>,
    /// The box that can stop it, while a page shows it.
    shown: Option<SurfaceId>,
    /// The person wants it to stop, and its code decides how.
    interrupt: bool,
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
    pub turns: Turns,
}

pub(crate) struct WaitingMacro {
    start: MacroStart,
    paused: Paused,
    waits_for: WaitsFor,
}

enum WaitsFor {
    /// The answer to the prompt a page shows.
    Answer,
    Time(Until),
    /// The person's next input to a modal form.
    Form,
    /// The program's own file dialog. The question is here until the program takes it.
    Files(Option<Box<FileDialog>>),
    /// The carrier's next turn.
    Turn,
}

struct Until {
    /// The local time it goes on at, a 1900-system serial.
    time: f64,
    /// The box that can stop it, while a page shows it.
    shown: Option<SurfaceId>,
}

impl WaitingMacro {
    fn until(&mut self) -> Option<&mut Until> {
        match &mut self.waits_for {
            WaitsFor::Time(until) => Some(until),
            _ => None,
        }
    }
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

/// The choice of an alert that goes on, and the one that does not.
const GO_ON: i32 = 1;
const STOP: i32 = 2;

/// The page shows a box while more than this many seconds of an `Application.Wait` are left.
const LONG_WAIT: f64 = 10.0;

/// The slices a run takes at once, so that a short macro is over before the page asks for anything else.
const FIRST_SLICES: u32 = 25;

/// The page shows a box for a run that takes more than this many seconds.
const LONG_RUN: f64 = 2.0;

fn choice(code: i32, label: impl Into<String>) -> AlertChoice {
    AlertChoice { code, label: label.into() }
}

/// The time of `until` as a person reads it at `now`.
fn time_text(until: f64, now: f64) -> String {
    let seconds = (until * 86_400.0).round() as i64;
    let (days, second) = (seconds.div_euclid(86_400) - now.floor() as i64, seconds.rem_euclid(86_400));
    let day = match days {
        i64::MIN..=0 => String::new(),
        1 => " tomorrow".into(),
        days => format!(" in {days} days"),
    };
    format!("{}:{:02}:{:02}{day}", second / 3600, second / 60 % 60, second % 60)
}

/// The prompt as the page shows it. VBA sums the buttons, the icon and the default button (Microsoft Learn, MsgBox
/// function).
fn body(question: DialogQuestion, stamp: Stamp) -> SurfaceBody {
    // One service runs at a time, and its surface tells one job from the next.
    let job = ServiceJob { id: 0, stamp };
    let prompt = match question {
        DialogQuestion::Until { .. } => unreachable!("the clock answers, not a page"),
        DialogQuestion::FormInput => unreachable!("the form's window answers"),
        DialogQuestion::NextTurn => unreachable!("the carrier's turn answers"),
        DialogQuestion::Opening { .. } => unreachable!("the opened workbook's macros answer"),
        DialogQuestion::FitContents { area, rows } => {
            return SurfaceBody::Service(Service::FitContents { job, area: Area::of(area), rows });
        }
        DialogQuestion::Print { sheets, areas, pages: (from, to), copies, preview } => {
            let areas: Vec<Area> = areas.into_iter().map(Area::of).collect();
            return SurfaceBody::Service(match (areas.is_empty(), preview) {
                (true, _) => match sheets.as_slice() {
                    &[sheet] if from.or(to).is_none() && copies == 1 => Service::PrintSheet { job, sheet: Sheet::of(sheet), preview },
                    sheets => Service::PrintSheets { job, sheets: sheets.iter().map(|sheet| Sheet::of(*sheet)).collect(), from, to, copies, preview },
                },
                (false, true) => Service::Preview { job, areas },
                (false, false) => Service::Print { job, areas, copies: 1 },
            });
        }
        DialogQuestion::Files(FileDialog { save, folder, title, types, type_index, suggested, multi_select }) => {
            return SurfaceBody::FilePrompt(FilePrompt {
                kind: match (folder, save) {
                    (true, _) => FileKind::Folder,
                    (false, true) => FileKind::SaveAs,
                    (false, false) => FileKind::Open,
                },
                filters: types.into_iter().map(|FileType { label, patterns }| FileFilter { label, patterns }).collect(),
                filter_index: type_index,
                suggested_name: suggested,
                multi_select,
                title,
            });
        }
        DialogQuestion::Confirm { text, accept, reason, opens } => {
            return SurfaceBody::Alert(Alert {
                text,
                choices: vec![choice(GO_ON, accept), choice(STOP, "Cancel")],
                default: GO_ON,
                reason: reason.into(),
                opens,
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
                    self.end_turns(&mut start);
                    self.end_macro_history(&mut start);
                    return Some((self.macro_receipt(&start.project, record, before), views));
                }
                MacroProgress::Waiting(DialogQuestion::NextTurn, paused) if start.turns.taken < FIRST_SLICES => {
                    self.begin_turn(&mut start);
                    progress = paused.answer(&mut self.session_mut(), DialogReply::NextTurn);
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
        if let DialogQuestion::NextTurn = question {
            self.park(start, paused, WaitsFor::Turn, before);
            return None;
        }
        self.end_turns(&mut start);
        if let DialogQuestion::Until { time } = question {
            // Without a clock no tick would ever take the run on.
            if local_time(&self.runtime).is_none() {
                return Some((start, paused));
            }
            self.park(start, paused, WaitsFor::Time(Until { time, shown: None }), before);
            return None;
        }
        if let DialogQuestion::FormInput = question {
            self.park(start, paused, WaitsFor::Form, before);
            return None;
        }
        if let DialogQuestion::Files(FileDialog { save: true, suggested: suggested @ None, .. }) = &mut question {
            *suggested = self.session().host().model().definitions().workbook_name().map(str::to_owned);
        }
        if let DialogQuestion::Files(dialog) = &question
            && self.macros.desktop()
            && self.runtime.shows_file_dialogs()
        {
            let dialog = Some(Box::new(dialog.clone()));
            self.park(start, paused, WaitsFor::Files(dialog), before);
            return None;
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
        self.park(start, paused, WaitsFor::Answer, before);
        None
    }

    /// Keep the run until its answer or its time comes. The page shows what the run has done so far, as Excel's
    /// window does behind a dialog.
    fn park(&mut self, start: MacroStart, paused: Paused, waits_for: WaitsFor, before: Stamp) {
        self.record_macro_changes(before, &paused.procedure());
        start.application.set_waiting(true);
        self.waiting_macro = Some(WaitingMacro { start, paused, waits_for });
    }

    fn begin_turn(&self, start: &mut MacroStart) {
        start.turns.taken += 1;
        if start.turns.since.is_none() {
            start.turns.since = local_time(&self.runtime);
        }
    }

    /// The run is over, or asks the person something.
    fn end_turns(&mut self, start: &mut MacroStart) {
        if let Some(id) = std::mem::take(&mut start.turns).shown {
            self.surfaces.withdraw(id);
        }
    }

    /// Whether a run goes on at the carrier's next turn.
    pub(crate) fn macro_runs(&self) -> bool {
        self.waiting_macro.as_ref().is_some_and(|waiting| matches!(waiting.waits_for, WaitsFor::Turn))
    }

    /// Take a run on that used up its slice. Whether there was one.
    pub(crate) fn take_turn(&mut self) -> bool {
        let Some(mut waiting) = self.waiting_macro.take_if(|waiting| matches!(waiting.waits_for, WaitsFor::Turn)) else {
            return false;
        };
        self.begin_turn(&mut waiting.start);
        self.show_running(&mut waiting);
        self.go_on(waiting, Came::Turn);
        true
    }

    /// Show the page that a long run can be stopped, unless its code forbids that.
    fn show_running(&mut self, waiting: &mut WaitingMacro) {
        let WaitingMacro { start, paused, .. } = waiting;
        if self.runtime.stop_raises_error().is_none() {
            if let Some(id) = start.turns.shown.take() {
                self.surfaces.withdraw(id);
            }
            return;
        }
        let long = |since| local_time(&self.runtime).is_some_and(|now| seconds_until(now, since) > LONG_RUN);
        if start.turns.shown.is_some() || start.turns.interrupt || !start.turns.since.is_some_and(long) {
            return;
        }
        let procedure = paused.procedure();
        let state = start.state.clone();
        let spec = SurfaceSpec {
            connection: start.connection,
            parent: None,
            modal: true,
            body: SurfaceBody::Alert(Alert {
                text: format!("{procedure} is running. Press Esc to stop it."),
                choices: vec![choice(STOP, "Stop")],
                default: STOP,
                reason: "run".into(),
                opens: None,
            }),
            owner: SurfaceOwner::Macro { procedure },
        };
        start.turns.shown = self.open_surface(spec, Box::new(move |outcome| run_box_ended(&state, outcome))).ok();
    }

    /// Show the page until when a macro waits, with a way to stop it. Whether a page shows it now.
    fn show_wait(&mut self, now: f64) -> bool {
        let Some(WaitingMacro { start, paused, waits_for: WaitsFor::Time(until) }) = &self.waiting_macro else { return false };
        let procedure = paused.procedure();
        let state = start.state.clone();
        let spec = SurfaceSpec {
            connection: start.connection,
            parent: None,
            modal: true,
            body: SurfaceBody::Alert(Alert {
                text: format!("{procedure} is waiting until {}.", time_text(until.time, now)),
                choices: vec![choice(GO_ON, "Keep waiting"), choice(STOP, "Stop")],
                default: GO_ON,
                reason: "wait".into(),
                opens: None,
            }),
            owner: SurfaceOwner::Macro { procedure },
        };
        let Ok(id) = self.open_surface(spec, Box::new(move |outcome| wait_box_ended(&state, outcome))) else { return false };
        if let Some(until) = self.waiting_macro.as_mut().and_then(WaitingMacro::until) {
            until.shown = Some(id);
        }
        true
    }

    /// The client on `connection` is gone. A run that waits for a time or for a form's window needs no
    /// page, so it goes on, and its end is told to nobody; a run at a prompt ends with the prompt.
    pub(crate) fn client_left(&mut self, connection: u64) {
        if self.pressed.as_ref().is_some_and(|(by, _)| *by == connection) {
            self.end_press();
        }
        if let Some(waiting) = &mut self.waiting_macro
            && !matches!(waiting.waits_for, WaitsFor::Answer)
            && waiting.start.connection == Some(connection)
        {
            waiting.start.connection = None;
            waiting.start.request = None;
        }
    }

    /// Go on with a run that was parked, with the answer or without one: nobody can continue it then, so it is
    /// given up.
    fn go_on(&mut self, waiting: WaitingMacro, came: Came) {
        let WaitingMacro { mut start, paused, waits_for } = waiting;
        start.application.set_waiting(false);
        let before = self.stamp();
        let reply = match came {
            Came::Time => Ok(DialogReply::TimeReached),
            Came::FormInput => Ok(DialogReply::FormInput),
            Came::Files(Some(paths)) => Ok(DialogReply::OwnFiles(paths)),
            Came::Files(None) => Ok(DialogReply::Cancelled),
            Came::Turn if std::mem::take(&mut start.turns.interrupt) => Ok(DialogReply::Interrupt),
            Came::Turn => Ok(DialogReply::NextTurn),
            Came::Surface(SurfaceOutcome::Answered(answer)) => Ok(self.reply(&start, answer)),
            Came::Surface(SurfaceOutcome::Ended(reason)) => Err(reason),
            Came::Stop => Err(SurfaceEnd::Cancelled),
        };
        if reply.is_err() {
            self.end_turns(&mut start);
        }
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
                let place = match waits_for {
                    WaitsFor::Turn => "",
                    WaitsFor::Time(_) => " while it waited",
                    WaitsFor::Answer | WaitsFor::Form | WaitsFor::Files(_) => " at its prompt",
                };
                (Err(Refusal::Excel { reason: format!("{procedure} was stopped{place}.") }), Vec::new())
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
            if question == DialogQuestion::NextTurn && start.turns.taken < FIRST_SLICES {
                self.begin_turn(&mut start);
                waiting = self.answer_started(Paused::Started(paused), DialogReply::NextTurn);
                continue;
            }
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
        self.end_turns(&mut start);
        self.end_macro_history(&mut start);
        self.session_mut().set_screen_updating(true);
        if std::mem::take(&mut self.macros.recalculate) {
            self.session_mut().dispatch(calc_host::SkinIntent::Recalculate);
        }
        self.record_macro_changes(before, &start.procedure);
        let click = self.session_mut().take_click();
        if let (Some((event, false)), Some(connection)) = (click, start.connection) {
            use calc_host::DocumentEvent as E;
            let (at, right) = match event {
                E::BeforeDoubleClick { at } => (Some(at), false),
                E::BeforeRightClick { areas } => (areas.first().map(|area| area.first()), true),
                _ => (None, false),
            };
            if let Some(at) = at {
                self.ended_clicks.push((connection, calc_skin::ViewRequest::FinishClick { at: calc_skin::grid::Key::of(at), right }));
            }
        }
    }

    /// The person clicked `areas`, and nothing else has come of it yet. Whether the page goes on with what the click does.
    pub(crate) fn tell_click(&mut self, areas: Vec<calc_skin::grid::Area>, right: bool) -> Result<bool, Refusal> {
        let areas = areas.into_iter().map(crate::grid_area).collect::<Result<Vec<_>, _>>()?;
        let first = *areas.first().ok_or_else(|| crate::invalid("Nothing was clicked."))?;
        let before = self.stamp();
        let told = {
            let mut session = self.session_mut();
            if right { session.notify_before_right_click(areas) } else { session.notify_before_double_click(first.first()) }
        };
        self.record_macro_changes(before, if right { "BeforeRightClick" } else { "BeforeDoubleClick" });
        Ok(told.map_err(|reason| Refusal::Excel { reason })? == Some(false))
    }

    /// The mouse button of `connection` went down on what it selects, or is up again: the events wait for the release.
    pub(crate) fn press(&mut self, connection: u64, down: bool) {
        self.end_press();
        if down {
            self.pressed = Some((connection, Rc::clone(&self.session)));
            self.session_mut().press_began();
        }
    }

    /// The press ends, in the workbook in which it began.
    fn end_press(&mut self) {
        let Some((_, session)) = self.pressed.take() else { return };
        let later = self.runtime.macro_waits();
        if !Rc::ptr_eq(&session, &self.session) {
            if let Ok(mut session) = session.try_borrow_mut() {
                session.press_ended(later);
            }
            return;
        }
        let before = self.stamp();
        let raised = self.session_mut().press_ended(later);
        if raised {
            self.record_macro_changes(before, "SelectionChange");
        }
    }

    /// Let the modeless forms of the workbook's project take their windows' input.
    fn serve_forms(&mut self, project: &Rc<WorkbookEvents>, before: Stamp) {
        let mut session = self.session_mut();
        if let Err(reason) = project.serve_forms(&mut session) {
            session.record_scheduled_macro_failure(reason);
        }
        drop(session);
        self.record_macro_changes(before, "UserForm");
    }

    fn end_macro_history(&mut self, start: &mut MacroStart) {
        if let Some(history) = start.history.take() {
            self.session_mut().end_macro_history(history, start.run.clone(), &start.procedure);
        }
    }

    /// Bring what the page is told up to what a macro has done since `before`.
    pub(crate) fn record_macro_changes(&mut self, before: Stamp, procedure: &str) {
        self.follow_changed_code();
        self.controls.due = true;
        self.collect_written_files();
        if self.selection_moved() {
            self.update_selection(SelectionCause::Macro { procedure: procedure.to_owned() });
        }
        self.record_touch(before, None, Vec::new());
        self.record_calculation(before, None);
    }

    /// Why nothing changes the workbook now.
    pub(crate) fn macro_waits(&self) -> Refusal {
        let reason = match self.waiting_macro.as_ref().map(|waiting| &waiting.waits_for) {
            Some(WaitsFor::Time(Until { time, .. })) => {
                let until = time_text(*time, local_time(&self.runtime).unwrap_or(*time));
                format!("A macro is waiting until {until}. Change the workbook when it has ended.")
            }
            Some(WaitsFor::Form) => "A form is open. Close it first.".into(),
            Some(WaitsFor::Turn) => "A macro is running. Change the workbook when it has ended.".into(),
            Some(WaitsFor::Files(_)) => "A macro is waiting for a file. Answer its dialog first.".into(),
            Some(WaitsFor::Answer) | None => "A macro is waiting for an answer. Answer its message first.".into(),
        };
        Refusal::Excel { reason }
    }

    pub(crate) fn has_macro_result(&self, connection: u64) -> bool {
        self.macro_results.iter().any(|done| done.connection == connection) || self.ended_clicks.iter().any(|(own, _)| *own == connection)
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

/// The person answered the box of a long wait, or its page is gone: then the next tick shows it to another.
fn wait_box_ended(state: &Weak<RefCell<State>>, outcome: SurfaceOutcome) {
    let Some(state) = state.upgrade() else { return };
    let mut state = state.borrow_mut();
    let Some(until) = state.waiting_macro.as_mut().and_then(WaitingMacro::until) else { return };
    until.shown = None;
    let waits = matches!(
        outcome,
        SurfaceOutcome::Answered(SurfaceAnswer::Choice(GO_ON)) | SurfaceOutcome::Ended(SurfaceEnd::Disconnected)
    );
    if !waits && let Some(waiting) = state.waiting_macro.take() {
        state.go_on(waiting, Came::Stop);
    }
}

/// The person stopped a run that takes long, or its page is gone: then another page gets the box.
fn run_box_ended(state: &Weak<RefCell<State>>, outcome: SurfaceOutcome) {
    let Some(state) = state.upgrade() else { return };
    let mut state = state.borrow_mut();
    let raises_error = state.runtime.stop_raises_error();
    let Some(mut waiting) = state.waiting_macro.take_if(|waiting| matches!(waiting.waits_for, WaitsFor::Turn)) else {
        return;
    };
    waiting.start.turns.shown = None;
    if !matches!(outcome, SurfaceOutcome::Ended(SurfaceEnd::Disconnected)) {
        if raises_error == Some(false) {
            state.go_on(waiting, Came::Stop);
            return;
        }
        waiting.start.turns.interrupt = raises_error == Some(true);
        // The code may go on after the error, and may then be stopped again.
        waiting.start.turns.since = None;
    }
    state.waiting_macro = Some(waiting);
}

/// Take a run on whose `Application.Wait` is over, or show a page that it still waits. Whether the page has news.
pub(crate) fn resume_due(host: &Rc<RefCell<State>>) -> bool {
    let Ok(mut state) = host.try_borrow_mut() else { return false };
    let Some(WaitingMacro { waits_for: WaitsFor::Time(Until { time, shown }), .. }) = state.waiting_macro else {
        return false;
    };
    let Some(now) = local_time(&state.runtime) else { return false };
    let left = seconds_until(time, now);
    if left > 0.0 {
        return left > LONG_WAIT && shown.is_none() && state.show_wait(now);
    }
    if let Some(id) = shown {
        state.surfaces.withdraw(id);
    }
    let waiting = state.waiting_macro.take().expect("it waits");
    state.go_on(waiting, Came::Time);
    true
}

/// The file dialog a macro waits for, once.
pub(crate) fn wanted_files(host: &Rc<RefCell<State>>) -> Option<FileDialog> {
    match &mut host.try_borrow_mut().ok()?.waiting_macro.as_mut()?.waits_for {
        WaitsFor::Files(dialog) => dialog.take().map(|dialog| *dialog),
        _ => None,
    }
}

/// The macro that waits for the program's file dialog goes on. Whether there was one.
pub(crate) fn choose_files(host: &Rc<RefCell<State>>, chosen: Option<Vec<String>>) -> bool {
    let Ok(mut state) = host.try_borrow_mut() else { return false };
    let Some(waiting) = state.waiting_macro.take_if(|waiting| matches!(waiting.waits_for, WaitsFor::Files(_))) else {
        return false;
    };
    state.go_on(waiting, Came::Files(chosen));
    true
}

/// Take a run on that waits at a modal form, whose window has input for it now. Whether one waited there.
pub(crate) fn resume_form(host: &Rc<RefCell<State>>) -> bool {
    let Ok(mut state) = host.try_borrow_mut() else { return false };
    let Some(waiting) = state.waiting_macro.take_if(|waiting| matches!(waiting.waits_for, WaitsFor::Form)) else {
        return false;
    };
    state.go_on(waiting, Came::FormInput);
    true
}

/// Show the prompt that an event or a macro the application started waits at, if there is one. `connection` is the
/// page whose request led to it.
pub(crate) fn show_started(host: &Rc<RefCell<State>>, connection: Option<u64>) {
    let Ok(mut state) = host.try_borrow_mut() else { return };
    let Some(project) = state.macros.project.clone() else { return };
    if calc_host_vba::calcforms::take_due() && !state.runtime.macro_waits() {
        let before = state.stamp();
        state.serve_forms(&project, before);
    }
    let Some(procedure) = project.waits_at_prompt() else { return };
    let before = state.stamp();
    let start = MacroStart {
        state: Rc::downgrade(host),
        connection: connection.filter(|connection| state.surfaces.listens(*connection)),
        request: None,
        project: project.clone(),
        run: procedure.clone(),
        procedure,
        history: state.session_mut().begin_macro_history(),
        application: state.runtime.begin_pausable_macro(),
        application_input: false,
        asked_at: before,
        turns: Turns::default(),
    };
    let waiting = project.take_prompt(&mut state.session_mut());
    state.advance_started(start, waiting, before);
}

impl Connection {
    /// This page goes on with its clicks whose macro waited and has ended.
    pub(crate) fn take_ended_clicks(&self, state: &mut State) {
        let (own, rest) = std::mem::take(&mut state.ended_clicks).into_iter().partition(|(connection, _)| *connection == self.id);
        state.ended_clicks = rest;
        let own: Vec<(u64, calc_skin::ViewRequest)> = own;
        if !own.is_empty() {
            let mut local = self.local.borrow_mut();
            local.macro_ended = true;
            local.macro_views.extend(own.into_iter().map(|(_, request)| request));
        }
    }

    /// Whether `message` may pass while a macro waits at a prompt: its answer, and what only looks.
    pub(crate) fn passes_waiting_macro(message: &Message) -> bool {
        use WorkbookRequest as R;
        matches!(message, Message::WorkbookRequest(
            R::Hello { .. } | R::AnswerSurface { .. } | R::GrantFile { .. } | R::SurfaceInput { .. } | R::Ask { .. } | R::Watch { .. }
                | R::Unwatch(_) | R::AcknowledgeTiles { .. } | R::ResetTiles | R::ReportScroll { .. }
                | R::AskScroll { .. } | R::Press { .. } | R::FormulaQuery(_) | R::PaneContent { .. }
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

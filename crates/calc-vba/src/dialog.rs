//! Answers for VBA and file dialogs supplied by the workbook host.

use calc_func::value::{GridArea, SheetId};
use calcvba_hal::{InputBoxCall, MsgBoxCall, wait};
use calcvba_oxir::OxTy;
use calcvba_runtime::Variant;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// Presents a prompt and returns one of its VBA button results, or no answer if the page closes.
pub type MsgBoxHandler = dyn Fn(&str, &[i32], Option<i32>) -> Option<i32> + Send + Sync;

/// Presents a prompt and its default. Cancel returns empty text, and a closed page returns `None`.
pub type InputBoxHandler = dyn Fn(&str, &str) -> Option<String> + Send + Sync;

/// Exact prompt or title text and the response the operator supplies for each dialog.
#[derive(Clone, Default)]
pub struct DialogAnswers {
    /// VBA button result by `MsgBox` prompt.
    pub msgbox: BTreeMap<String, i32>,
    /// Choose the displayed default button when a `MsgBox` prompt has no explicit response.
    pub msgbox_default_button: bool,
    /// Ask an interactive host when a `MsgBox` has no scripted response.
    pub msgbox_handler: Option<Arc<MsgBoxHandler>>,
    /// Text response by `InputBox` prompt.
    pub inputbox: BTreeMap<String, String>,
    /// Ask an interactive host when an `InputBox` has no scripted response.
    pub inputbox_handler: Option<Arc<InputBoxHandler>>,
    /// File path (or `None` for Cancel) by `Application.GetOpenFilename` title (`""` when omitted).
    pub file_open: BTreeMap<String, Option<String>>,
    /// File path (or `None` for Cancel) by `Application.GetSaveAsFilename` title (`""` when omitted).
    pub file_save: BTreeMap<String, Option<String>>,
    /// UserForm names the operator explicitly wants closed after activation in a headless run.
    pub userform_close: BTreeSet<String>,
}

/// The response that the command supplied to VBA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogAnswer {
    /// A VBA `MsgBox` button result.
    Button(i32),
    /// A VBA `MsgBox` result chosen by its default-button setting.
    DefaultButton(i32),
    /// Text typed into a VBA `InputBox`.
    Text(String),
    /// A picked path in Windows persona form, or `None` when the dialog was cancelled.
    File(Option<String>),
    /// Close the named UserForm after its activation.
    CloseForm,
}

/// One dialog attempted during the command. A missing answer leaves the call unavailable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogCall {
    /// The VBA runtime member name.
    pub member: &'static str,
    /// The prompt, if it could be read as VBA text.
    pub prompt: Option<String>,
    /// The explicit answer that was used.
    pub answer: Option<DialogAnswer>,
}

/// A prompt a paused run waits at, with its VBA arguments. An argument the call omits is `None`.
#[derive(Clone, Debug, PartialEq)]
pub enum DialogQuestion {
    MsgBox {
        prompt: String,
        title: Option<String>,
        /// VBA's `Buttons` argument: the buttons, the icon and the default button, summed.
        buttons: i32,
        help: Option<DialogHelp>,
    },
    InputBox {
        prompt: String,
        title: Option<String>,
        default: String,
        /// Points from the left and top of the screen.
        position: Option<(f64, f64)>,
        help: Option<DialogHelp>,
    },
    /// The host application's own input box, `Application.InputBox`.
    ApplicationInput {
        prompt: String,
        title: Option<String>,
        default: Option<String>,
        /// Points from the left and top of the screen.
        position: Option<(f64, f64)>,
        help: Option<DialogHelp>,
        /// The sum of the kinds of value it accepts.
        type_mask: u16,
    },
    /// `Application.GetOpenFilename` or `GetSaveAsFilename`.
    Files(calc_object_model::FileDialog),
    /// The host asks before it goes on, as with `Worksheet.Delete` while `DisplayAlerts` is on. With `opens`, the page
    /// opens this web or mail address when the person accepts.
    Confirm { text: String, accept: String, reason: &'static str, opens: Option<String> },
    /// `Range.AutoFit`: measure the displayed text of the rows or columns of an area. Nobody is asked.
    FitContents { area: GridArea, rows: bool },
    /// `PrintOut` or `PrintPreview` of sheets, or of cells of one.
    /// `pages` are the first and the last one of the whole job.
    Print { sheets: Vec<SheetId>, areas: Vec<GridArea>, pages: (Option<u32>, Option<u32>), copies: u32, preview: bool },
    /// `Application.Wait`: go on at this local time, a 1900-system serial. Nobody is asked.
    Until { time: f64 },
    /// A modal UserForm waits for the person's next input, which its own window brings.
    FormInput,
    /// `Workbooks.Open` opened this workbook, whose own macros run before the call returns. Nobody is asked, and the
    /// questions of those macros take this one's place.
    Opening { workbook: u64 },
    /// The run has used up a slice of steps and goes on at the host's next turn. Nobody is asked.
    NextTurn,
}

/// The help file and context number a prompt's Help button opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogHelp {
    pub file: String,
    pub context: i32,
}

/// What a paused run is given for its prompt.
#[derive(Clone, Debug)]
pub enum DialogReply {
    /// A `MsgBox` result.
    Button(i32),
    /// The text of an `InputBox`.
    Text(String),
    /// A value of `Application.InputBox`.
    Value(calc_object_model::AutoValue),
    /// The address of the range picked for `Application.InputBox`, with its worksheet.
    Range(String),
    /// The paths of the files granted, in the macro's own file namespace.
    Files(Vec<String>),
    /// Files or a folder of the computer that the program runs on, chosen in its own dialog, by the computer's paths.
    OwnFiles(Vec<String>),
    /// The person goes on with what the host asked about.
    Confirmed,
    /// The sizes of the rows or columns measured for `Range.AutoFit`.
    Sizes(Vec<(u32, f64)>),
    /// The worksheet was printed or its preview was closed.
    Printed,
    /// The time to wait for has come.
    TimeReached,
    /// The form's window has input.
    FormInput,
    /// The macros that this workbook runs as it opens have ended.
    Opened { workbook: u64 },
    /// The host's next turn has come.
    NextTurn,
    /// It has, and the person wants the run to stop: VBA's error 18.
    Interrupt,
    /// Cancel, which VBA gets as empty text from its own `InputBox`.
    Cancelled,
    /// The prompt could not be shown: the call fails as it does where there are no dialogs.
    Unavailable,
}

/// The prompts of a run that can wait for their answers ([`crate::events::PausedRun`]).
#[derive(Default)]
pub(crate) struct Exchange {
    pub question: Option<DialogQuestion>,
    pub reply: Option<DialogReply>,
    /// Every dialog the run reached. One without an answer could not wait.
    pub calls: Vec<DialogCall>,
    /// The project whose events may wait with the run.
    pub project: usize,
    /// The event handlers that wait, innermost first.
    pub handlers: Vec<crate::events::PausedRaise>,
    /// An event that the running host call raised waits.
    pub event_waits: bool,
    /// The call that raised it is then made in full again, because its handlers decide what it does.
    pub again: bool,
    /// The running host call is such a call: the reply is for what it waits for, not for the call.
    pub remade: bool,
    /// The procedures of `Application.Run` that wait, innermost first.
    pub procedures: Vec<crate::events::PausedProcedure>,
    /// The host calls that wait for those events and nested procedures, innermost first: what one returned
    /// before its events, or `None` for one that is made in full again (`Application.Run`).
    pub results: Vec<Option<Result<Variant, calcvba_host_api::TypedFault>>>,
}

/// The exchange of the run a page answers, if one is active.
pub(crate) fn exchange<T>(use_it: impl FnOnce(&mut Exchange) -> T) -> Option<T> {
    WAITING.is_set().then(|| WAITING.with(|exchange| use_it(&mut exchange.borrow_mut())))
}

/// Make a host call of a running procedure, whose events may wait for the page. The call then fails for
/// now. Made again, it goes on with its events through `resume` and returns what it returned before them.
pub(crate) fn with_events(
    call: impl FnOnce() -> Result<Variant, calcvba_host_api::TypedFault>,
    resume: impl FnOnce(),
) -> Result<Variant, calcvba_host_api::TypedFault> {
    let made = if wait::repeated() { exchange(|exchange| exchange.results.pop()).flatten() } else { None };
    exchange(|exchange| exchange.remade = matches!(made, Some(None)));
    let result = match made.flatten() {
        Some(result) => {
            let _ = wait::take_repeated();
            resume();
            result
        }
        None => call(),
    };
    if exchange(|exchange| std::mem::take(&mut exchange.event_waits)) != Some(true) {
        return result;
    }
    assert!(wait::request(), "an event waits only where its call can");
    exchange(|exchange| {
        let again = std::mem::take(&mut exchange.again);
        exchange.results.push((!again).then_some(result));
    });
    Err(calcvba_host_api::TypedFault {
        number: 5,
        description: "The event waits for its answer".into(),
        source: None,
        help_file: None,
        help_context: None,
    })
}

scoped_tls_hkt::scoped_thread_local!(static WAITING: RefCell<Exchange>);

pub(crate) fn exchanging<T>(exchange: &RefCell<Exchange>, call: impl FnOnce() -> T) -> T {
    WAITING.set(exchange, call)
}

/// The answer to a prompt that a page answers later. `None` when no such run is active. The error
/// parks the run at this call when it can wait, and otherwise reaches VBA.
fn ask(
    member: &'static str,
    prompt: Option<String>,
    question: impl FnOnce(String) -> Option<DialogQuestion>,
) -> Option<Result<DialogReply, &'static str>> {
    if !WAITING.is_set() {
        return None;
    }
    Some(WAITING.with(|exchange| {
        let mut exchange = exchange.borrow_mut();
        let record = |exchange: &mut Exchange, answer| {
            exchange.calls.push(DialogCall { member, prompt: prompt.clone(), answer });
        };
        if wait::take_repeated()
            && let Some(reply) = exchange.reply.take()
        {
            let answer = match &reply {
                DialogReply::Button(button) => Some(DialogAnswer::Button(*button)),
                DialogReply::Text(text) => Some(DialogAnswer::Text(text.clone())),
                DialogReply::Value(value) => Some(DialogAnswer::Text(value.as_text().unwrap_or_else(|| format!("{value:?}")))),
                DialogReply::Range(address) => Some(DialogAnswer::Text(address.clone())),
                DialogReply::Files(paths) | DialogReply::OwnFiles(paths) => Some(DialogAnswer::File(Some(paths.join(";")))),
                DialogReply::Confirmed => Some(DialogAnswer::Text("confirmed".into())),
                DialogReply::Cancelled => Some(DialogAnswer::Text(String::new())),
                DialogReply::Unavailable | DialogReply::Sizes(_) | DialogReply::Printed | DialogReply::TimeReached
                | DialogReply::FormInput | DialogReply::Opened { .. } | DialogReply::NextTurn | DialogReply::Interrupt => None,
            };
            record(&mut exchange, answer);
            return match reply {
                DialogReply::Unavailable => Err("The page cannot show this prompt"),
                reply => Ok(reply),
            };
        }
        let question = prompt.clone().and_then(question);
        if question.is_some() && wait::request() {
            exchange.question = question;
            return Err("The prompt waits for its answer");
        }
        record(&mut exchange, None);
        Err("A prompt cannot wait for its answer here")
    }))
}

/// What became of a call that waits for something other than a person's answer: the page's fonts, its printer or a time.
pub enum Served {
    Reply(DialogReply),
    /// `question` had nothing for the page to do.
    Withdrawn,
    /// The call fails for now, and is made again: with the reply, or to call `question` again when an event that
    /// it raised waited.
    Later,
    /// The run cannot wait at this call, so it fails.
    CannotWait,
}

/// Have the page do `question`, which is called once for the whole call. `None` when no page runs the macro.
pub fn serve(question: impl FnOnce() -> Option<DialogQuestion>) -> Option<Served> {
    if !WAITING.is_set() {
        return None;
    }
    if wait::take_repeated()
        && let Some(reply) = WAITING.with(|exchange| {
            let mut exchange = exchange.borrow_mut();
            if exchange.remade { None } else { exchange.reply.take() }
        })
    {
        return Some(Served::Reply(reply));
    }
    // Outside the loan: it may raise an event whose handler prompts.
    let Some(question) = question() else {
        // An event that may withdraw the question waits itself.
        let waits = exchange(|exchange| {
            exchange.again = exchange.event_waits;
            exchange.again
        });
        return Some(if waits == Some(true) { Served::Later } else { Served::Withdrawn });
    };
    // One thing at a time: an event this call raised may wait already.
    if exchange(|exchange| exchange.event_waits) == Some(false) && wait::request() {
        WAITING.with(|exchange| exchange.borrow_mut().question = Some(question));
        return Some(Served::Later);
    }
    Some(Served::CannotWait)
}

/// The workbook that the host call being made opened, when it waited for that workbook's macros and goes on now.
pub fn opened() -> Option<u64> {
    if !WAITING.is_set() || !wait::repeated() {
        return None;
    }
    let reply = exchange(|exchange| exchange.reply.take_if(|reply| matches!(reply, DialogReply::Opened { .. }))).flatten();
    let Some(DialogReply::Opened { workbook }) = reply else { return None };
    wait::take_repeated();
    Some(workbook)
}

/// Whether the host call being made is a macro's and can wait for the page.
pub fn call_can_wait() -> bool {
    WAITING.is_set() && wait::allowed()
}

fn help(file: &Variant, context: &Variant) -> Option<DialogHelp> {
    let file = optional_text(file)?;
    let context = long_argument(context).unwrap_or(0);
    Some(DialogHelp { file, context })
}

fn optional_text(value: &Variant) -> Option<String> {
    (value.vtype() != calcvba_runtime::VarType::Empty).then(|| text_argument(value)).flatten()
}

pub(crate) fn long_argument(value: &Variant) -> Option<i32> {
    super::runtime::coerce_argument(value.clone(), &OxTy::Long).ok()?.as_i32()
}

/// VBA's `MsgBox` in the host the running macro has: `None` leaves it to the platform.
pub(crate) fn msg_box(call: &MsgBoxCall) -> Result<Option<Variant>, &'static str> {
    let buttons = long_argument(&call.buttons).unwrap_or(0);
    let asked = ask("MsgBox", text_argument(&call.prompt), |prompt| {
        // The button sets VBA documents: vbOKOnly (0) to vbRetryCancel (5).
        (buttons & 0xf <= 5).then(|| DialogQuestion::MsgBox {
            prompt,
            title: optional_text(&call.title),
            buttons,
            help: help(&call.help_file, &call.context),
        })
    });
    match asked {
        Some(Ok(DialogReply::Button(button))) => Ok(Some(Variant::from_i32(button))),
        Some(Ok(_)) => Err("The answer is not a message box button"),
        Some(Err(reason)) => Err(reason),
        None => msgbox(&call.prompt, &call.buttons),
    }
}

/// VBA's `InputBox` in the host the running macro has: `None` leaves it to the platform.
pub(crate) fn input_box(call: &InputBoxCall) -> Result<Option<Variant>, &'static str> {
    let asked = ask("InputBox", text_argument(&call.prompt), |prompt| {
        let default = text_argument(&call.default).unwrap_or_default();
        // Twips: 20 to the point.
        let place = |value: &Variant| long_argument(value).map(|twips| f64::from(twips) / 20.0);
        let [left, top] = &call.position;
        Some(DialogQuestion::InputBox {
            prompt,
            title: optional_text(&call.title),
            default: inputbox_line(&default, 255).to_owned(),
            position: ([left, top].into_iter().any(|at| at.vtype() != calcvba_runtime::VarType::Empty))
                .then(|| (place(left).unwrap_or(0.0), place(top).unwrap_or(0.0))),
            help: help(&call.help_file, &call.context),
        })
    });
    match asked {
        Some(Ok(DialogReply::Text(text))) => Ok(Some(Variant::from_string(inputbox_line(&text, 254)))),
        Some(Ok(DialogReply::Cancelled)) => Ok(Some(Variant::from_string(""))),
        Some(Ok(_)) => Err("The answer is not input box text"),
        Some(Err(reason)) => Err(reason),
        None => inputbox(&call.prompt, &call.default),
    }
}

/// `Application.InputBox` in a run whose page answers later; `None` where there is no such run.
pub fn application_input(question: &DialogQuestion) -> Option<Result<DialogReply, &'static str>> {
    let DialogQuestion::ApplicationInput { prompt, .. } = question else { return None };
    ask("Application.InputBox", Some(prompt.clone()), |_| Some(question.clone()))
}

/// A file dialog in a run whose page answers later; `None` where there is no such run.
pub fn pick_files(dialog: &calc_object_model::FileDialog) -> Option<Result<DialogReply, &'static str>> {
    let member = match (dialog.folder, dialog.save) {
        (true, _) => "FileDialog.Show",
        (false, true) => "GetSaveAsFilename",
        (false, false) => "GetOpenFilename",
    };
    let title = Some(dialog.title.clone().unwrap_or_default());
    ask(member, title, |_| Some(DialogQuestion::Files(dialog.clone())))
}

/// Ask the person to confirm `text` where a page runs the macro; `None` where none does.
pub fn confirm(text: &str, accept: &str, reason: &'static str, opens: Option<&str>) -> Option<Result<DialogReply, &'static str>> {
    ask("Confirm", Some(text.to_owned()), |text| Some(DialogQuestion::Confirm { text, accept: accept.to_owned(), reason, opens: opens.map(str::to_owned) }))
}

scoped_tls_hkt::scoped_thread_local!(static ACTIVE: for<'a> (
    &'a DialogAnswers, &'a RefCell<Vec<DialogCall>>
));

/// The steps of a run between two turns of its host: some hundredths of a second of plain VBA.
pub(crate) const SLICE: u64 = 200_000;

impl Exchange {
    /// Run a slice that starts, or goes on with `reply`. Code that cannot wait has `max_steps`.
    pub(crate) fn slice<T>(exchange: &RefCell<Self>, max_steps: u64, call: impl FnOnce() -> T) -> T {
        let _slices = wait::slices(SLICE, max_steps);
        // They answer no call.
        let turn = exchange.borrow_mut().reply.take_if(|reply| matches!(reply, DialogReply::NextTurn | DialogReply::Interrupt));
        if let Some(DialogReply::Interrupt) = turn {
            wait::interrupt();
        }
        let result = exchanging(exchange, call);
        if wait::take_sliced() {
            exchange.borrow_mut().question = Some(DialogQuestion::NextTurn);
        }
        result
    }
}

impl DialogAnswers {
    /// Supply answers for this call and return a record of each dialog it reached.
    pub fn capture<T>(&self, call: impl FnOnce() -> T) -> (T, Vec<DialogCall>) {
        let attempts = RefCell::new(Vec::new());
        let result = ACTIVE.set((self, &attempts), call);
        (result, attempts.into_inner())
    }
}

fn msgbox(prompt: &Variant, style: &Variant) -> Result<Option<Variant>, &'static str> {
    let mut unanswered = false;
    let answer = answer("MsgBox", prompt, |answers, prompt| {
        let style = super::runtime::coerce_argument(style.clone(), &OxTy::Long)
            .ok()?
            .as_i32()?;
        // The low nibble selects the buttons. MS-VBAL MsgBox lists the available results.
        let buttons: &[i32] = match style & 0xf {
            0 => &[1],
            1 => &[1, 2],
            2 => &[3, 4, 5],
            3 => &[6, 7, 2],
            4 => &[6, 7],
            5 => &[4, 2],
            _ => &[],
        };
        let index = ((style & 0x300) >> 8) as usize;
        let default_button = buttons.get(index).copied();
        if let Some(&choice) = answers.msgbox.get(prompt) {
            buttons.contains(&choice).then_some(DialogAnswer::Button(choice))
        } else if answers.msgbox_default_button {
            default_button.map(DialogAnswer::DefaultButton)
        } else if let Some(handler) = answers.msgbox_handler.as_ref().filter(|_| !buttons.is_empty()) {
            let choice = handler(prompt, buttons, default_button)
                .filter(|button| buttons.contains(button));
            unanswered = choice.is_none();
            choice.map(DialogAnswer::Button)
        } else {
            None
        }
    });
    if unanswered {
        Err("The browser did not answer the VBA message box")
    } else {
        Ok(answer)
    }
}

fn inputbox(prompt: &Variant, default: &Variant) -> Result<Option<Variant>, &'static str> {
    let mut unanswered = false;
    let reply = answer("InputBox", prompt, |answers, prompt| {
        if let Some(text) = answers.inputbox.get(prompt) {
            return Some(DialogAnswer::Text(text.clone()));
        }
        let handler = answers.inputbox_handler.as_ref()?;
        let default = text_argument(default).unwrap_or_default();
        let text = handler(prompt, inputbox_line(&default, 255));
        unanswered = text.is_none();
        text.map(|text| DialogAnswer::Text(inputbox_line(&text, 254).to_owned()))
    });
    if unanswered {
        Err("The browser did not answer the VBA input box")
    } else {
        Ok(reply)
    }
}

/// VBA's single-line input field and result limit (Microsoft Learn, InputBox function).
fn inputbox_line(text: &str, max_units: usize) -> &str {
    let mut units = 0;
    for (offset, ch) in text.char_indices() {
        units += ch.len_utf16();
        if matches!(ch, '\r' | '\n') || units > max_units {
            return &text[..offset];
        }
    }
    text
}

fn text_argument(value: &Variant) -> Option<String> {
    super::runtime::coerce_argument(value.clone(), &OxTy::Str)
        .ok()
        .and_then(|value| value.as_bstr().map(|text| text.to_string()))
}

pub(crate) fn userform_close(name: &str) -> bool {
    if !ACTIVE.is_set() {
        return false;
    }
    ACTIVE.with(|(answers, attempts)| {
        let close = answers.userform_close.contains(name);
        attempts.borrow_mut().push(DialogCall {
            member: "UserForm.Show",
            prompt: Some(name.to_owned()),
            answer: close.then_some(DialogAnswer::CloseForm),
        });
        close
    })
}

fn answer(
    member: &'static str,
    prompt: &Variant,
    lookup: impl FnOnce(&DialogAnswers, &str) -> Option<DialogAnswer>,
) -> Option<Variant> {
    if !ACTIVE.is_set() {
        return None;
    }
    ACTIVE.with(|(answers, attempts)| {
        let prompt = text_argument(prompt);
        let answer = prompt.as_deref().and_then(|text| lookup(answers, text));
        let result = match &answer {
            Some(DialogAnswer::Button(value) | DialogAnswer::DefaultButton(value)) => {
                Some(Variant::from_i32(*value))
            }
            Some(DialogAnswer::Text(value)) => Some(Variant::from_string(value.as_str())),
            Some(DialogAnswer::File(_) | DialogAnswer::CloseForm) | None => None,
        };
        attempts.borrow_mut().push(DialogCall {
            member,
            prompt,
            answer,
        });
        result
    })
}

/// Answer `Application.GetOpenFilename` from the active headless [`DialogAnswers`], if set.
pub fn file_open(
    title: Option<&str>,
    translate: impl FnOnce(&str) -> Result<String, String>,
) -> Option<Result<Option<String>, String>> {
    file_answer("GetOpenFilename", title, |answers| &answers.file_open, translate)
}

/// Answer `Application.GetSaveAsFilename` from the active headless [`DialogAnswers`], if set.
pub fn file_save(
    title: Option<&str>,
    translate: impl FnOnce(&str) -> Result<String, String>,
) -> Option<Result<Option<String>, String>> {
    file_answer("GetSaveAsFilename", title, |answers| &answers.file_save, translate)
}

fn file_answer(
    member: &'static str,
    title: Option<&str>,
    table: impl FnOnce(&DialogAnswers) -> &BTreeMap<String, Option<String>>,
    translate: impl FnOnce(&str) -> Result<String, String>,
) -> Option<Result<Option<String>, String>> {
    if !ACTIVE.is_set() {
        return None;
    }
    ACTIVE.with(|(answers, attempts)| {
        let map = table(answers);
        let key = title.unwrap_or("");
        let entry = map.get(key).or_else(|| title.and_then(|_| map.get("")));
        let (recorded, result) = match entry {
            Some(None) => (Some(DialogAnswer::File(None)), Some(Ok(None))),
            Some(Some(raw)) => match translate(raw) {
                Ok(mapped) => (
                    Some(DialogAnswer::File(Some(mapped.clone()))),
                    Some(Ok(Some(mapped))),
                ),
                Err(reason) => (None, Some(Err(reason))),
            },
            None => (None, None),
        };
        attempts.borrow_mut().push(DialogCall {
            member,
            prompt: title.map(str::to_owned),
            answer: recorded,
        });
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn file_dialog_answers_record_mapped_path_cancel_and_missing() {
        let mut answers = DialogAnswers::default();
        answers
            .file_open
            .insert("Open".into(), Some("/host/a.txt".into()));
        answers.file_open.insert("Cancel".into(), None);
        answers
            .file_save
            .insert(String::new(), Some("/host/out.txt".into()));

        let ((open, cancel, save, missing), calls) = answers.capture(|| {
            let open = file_open(Some("Open"), |raw| Ok(format!(r"D:\Mapped\{raw}")));
            let cancel = file_open(Some("Cancel"), |_| unreachable!("cancel skips translate"));
            let save = file_save(Some("Any Title"), |raw| Ok(format!(r"D:\Save\{raw}")));
            let missing = file_open(Some("Missing"), |_| unreachable!());
            (open, cancel, save, missing)
        });

        assert_eq!(open, Some(Ok(Some(r"D:\Mapped\/host/a.txt".into()))));
        assert_eq!(cancel, Some(Ok(None)));
        assert_eq!(save, Some(Ok(Some(r"D:\Save\/host/out.txt".into()))));
        assert_eq!(missing, None);
        assert_eq!(calls.len(), 4);
        assert_eq!(
            calls[0].answer,
            Some(DialogAnswer::File(Some(r"D:\Mapped\/host/a.txt".into())))
        );
        assert_eq!(calls[1].answer, Some(DialogAnswer::File(None)));
        assert_eq!(
            calls[2].answer,
            Some(DialogAnswer::File(Some(r"D:\Save\/host/out.txt".into())))
        );
        assert_eq!(calls[3].answer, None);
    }
}

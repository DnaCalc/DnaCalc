//! The questions a paused macro asks: VBA's MsgBox and InputBox (UI_PLAN U3.03, dc-6jmhe).
//!
//! The host owns the question and waits ([`calc_skin::SurfaceRequest`]); this draws the top one over whatever the
//! window shows and sends its one answer. Its inside is a form of CalcForms ([`super::question`]) in a native modal
//! dialog, so closing it gives the focus back to where it was. A modal surface with no presenter here is answered as refused, so its caller never hangs.

use super::question::{self, Button, ENTRY, Field, Icon, Question, marks};
use crate::Session;
use calc_skin::{
    Alert, AlertChoice, Capability, EntryFault, HelpTopic, MsgBoxButtons, MsgBoxIcon, Prompt, PromptPosition, PromptValue, Refusal, SurfaceAnswer,
    SurfaceBody, SurfaceFault, SurfaceId,
};
use crate::pane_form::KeyInput;
use dna_forms::{Event, Handle, Value};
use leptos::prelude::*;

/// The title Excel gives a prompt without one is its own name.
const APPLICATION: &str = calc_identity::THIS.name;

/// The caption of a `MsgBox` result, with its access key.
fn button(code: i32) -> (&'static str, Option<char>) {
    match code {
        1 => ("OK", None),
        2 => ("Cancel", None),
        3 => ("Abort", Some('a')),
        4 => ("Retry", Some('r')),
        5 => ("Ignore", Some('i')),
        6 => ("Yes", Some('y')),
        7 => ("No", Some('n')),
        _ => ("", None),
    }
}

/// What Escape and the close box answer: Cancel where there is one and OK where it is alone. A box of Yes and No,
/// or of Abort, Retry and Ignore, takes neither (Microsoft, MessageBox function).
fn dismissal(buttons: MsgBoxButtons) -> Option<i32> {
    match buttons {
        MsgBoxButtons::Ok => Some(1),
        MsgBoxButtons::OkCancel | MsgBoxButtons::YesNoCancel | MsgBoxButtons::RetryCancel => Some(2),
        MsgBoxButtons::YesNo | MsgBoxButtons::AbortRetryIgnore => None,
    }
}

/// The result an access key answers.
fn pressed(buttons: MsgBoxButtons, key: &str) -> Option<i32> {
    let mut letters = key.chars();
    let letter = letters.next().filter(|_| letters.next().is_none())?.to_ascii_lowercase();
    buttons.results().iter().copied().find(|code| button(*code).1 == Some(letter))
}

fn icon(icon: MsgBoxIcon) -> Icon {
    let (name, label, ground, mark) = match icon {
        MsgBoxIcon::Critical => (
            "critical",
            "Error",
            r##"<circle cx="12" cy="12" r="12" fill="#B3261E"/>"##,
            r##"<path d="M8 8l8 8M16 8l-8 8" fill="none" stroke="#FFFFFF" stroke-width="2"/>"##,
        ),
        MsgBoxIcon::Question => (
            "question",
            "Question",
            r##"<circle cx="12" cy="12" r="12" fill="#0067C0"/>"##,
            r##"<path d="M8.5 9.5a3.5 3.5 0 1 1 5.2 3c-1.2.7-1.7 1.2-1.7 2.5M12 16.8v2" fill="none" stroke="#FFFFFF" stroke-width="2"/>"##,
        ),
        MsgBoxIcon::Exclamation => (
            "exclamation",
            "Warning",
            r##"<rect width="24" height="24" rx="4" fill="#FFC83D"/>"##,
            r##"<path d="M12 5.5v8.5M12 16.5v2" fill="none" stroke="#1B1B1B" stroke-width="2"/>"##,
        ),
        MsgBoxIcon::Information => (
            "information",
            "Information",
            r##"<circle cx="12" cy="12" r="12" fill="#0067C0"/>"##,
            r##"<path d="M12 10.5v8M12 6v2" fill="none" stroke="#FFFFFF" stroke-width="2"/>"##,
        ),
    };
    Icon { name, label, ground, mark }
}

#[derive(Clone, Copy)]
pub(super) struct Asked {
    pub(super) session: Session,
    pub(super) id: SurfaceId,
    element: NodeRef<leptos::html::Dialog>,
    pub(super) error: RwSignal<Option<String>>,
    /// The message box over this one: what is wrong with the last entry.
    wrong: RwSignal<Option<&'static str>>,
    /// What `Application.InputBox` takes.
    kinds: Option<u16>,
}

/// What the message box says of an entry the prompt does not take.
fn fault_text(why: EntryFault) -> &'static str {
    match why {
        EntryFault::Number => "Number is not valid.",
        EntryFault::Text => "Text is not valid.",
        EntryFault::Logical => "Logical value is not valid.",
        EntryFault::Array => "Array value is not valid.",
        EntryFault::Reference => "The reference is not valid, or a reference is needed here. Select the cells with the mouse, or type a reference such as A1.",
        EntryFault::Formula => "There is a problem with this formula.",
        EntryFault::Incomplete => "This is an incomplete formula.",
    }
}

impl Asked {
    pub(super) fn answer(self, answer: SurfaceAnswer) {
        self.error.set(None);
        self.session.answer_surface(self.id, answer, move |sent| {
            if let Err(why) = sent {
                match (&why, self.kinds) {
                    (Refusal::SurfaceRefused { why: SurfaceFault::Entry { why, silent }, .. }, _) => {
                        self.wrong.try_set((!silent).then(|| fault_text(*why)));
                    }
                    (Refusal::SurfaceRefused { why: SurfaceFault::WrongType, .. }, Some(_)) => {
                        self.error.try_set(Some("DNA Calc cannot read that entry.".into()));
                    }
                    _ => {
                        self.error.try_set(Some(crate::refusal_text(why)));
                    }
                }
            }
        });
    }
}

/// The host's top modal question, drawn. The window mounts this once, over its views.
pub fn mount_prompts(session: Session) -> impl IntoView {
    // A job that holds nobody up, as the pane of an add-in asks for.
    let begun = StoredValue::new(std::collections::BTreeSet::new());
    Effect::new(move |_| {
        for request in session.surfaces() {
            if let SurfaceBody::Service(service) = request.body
                && !request.modal
                && begun.try_update_value(|begun| begun.insert(request.id)) == Some(true)
            {
                crate::services::run(session, request.id, service);
            }
        }
    });
    let top = Memo::new(move |_| session.top_modal_surface());
    move || {
        let request = top.get()?;
        let kinds = match &request.body {
            SurfaceBody::Prompt(Prompt::ApplicationInput { type_mask, .. }) => Some(*type_mask),
            _ => None,
        };
        let asked = Asked { session, id: request.id, element: NodeRef::new(), error: RwSignal::new(None), wrong: RwSignal::new(None), kinds };
        match request.body {
            SurfaceBody::Prompt(Prompt::MsgBox { title, text, buttons, icon, default_button, help }) => {
                Some(msg_box(asked, title, text, buttons, icon, default_button, help).into_any())
            }
            SurfaceBody::Prompt(Prompt::InputBox { title, prompt, default, position, help }) => {
                Some(input_box(asked, title, prompt, default, position, help, None).into_any())
            }
            SurfaceBody::Prompt(Prompt::ApplicationInput { title, prompt, default, position, help, type_mask }) => {
                let default = match default {
                    Some(PromptValue::Text(text) | PromptValue::Entry(text)) => text,
                    Some(PromptValue::Number(number)) => number.to_string(),
                    _ => String::new(),
                };
                let title = title.or_else(|| Some("Input".into()));
                Some(input_box(asked, title, prompt, default, position, help, Some(type_mask)).into_any())
            }
            SurfaceBody::Alert(alert) => Some(alert_box(asked, alert).into_any()),
            SurfaceBody::FilePrompt(prompt) => Some(super::file_prompt::view(asked, prompt).into_any()),
            SurfaceBody::Service(service) => {
                crate::services::run(session, request.id, service);
                None
            }
            // An add-in's dialog box, which `crate::form_panes` shows.
            SurfaceBody::Pane(_) => None,
            _ => {
                asked.answer(SurfaceAnswer::Refused(Refusal::NotAvailableHere { capability: Capability::Vba, route: None }));
                None
            }
        }
    }
}

type SheetUse = Box<dyn Fn(calc_skin::grid::Sheet) -> Option<String>>;

/// What the installed views say of a sheet that is about to go.
#[derive(Clone, Copy)]
struct SheetUses(StoredValue<Vec<SheetUse>, LocalStorage>);

impl Default for SheetUses {
    fn default() -> Self {
        Self(StoredValue::new_local(Vec::new()))
    }
}

/// A view that shows cells of worksheets says here, in one sentence, what it shows of a sheet. The question before
/// that sheet is deleted repeats it. The answer may read signals: it is drawn again when they change.
pub fn sheet_use(session: Session, says: impl Fn(calc_skin::grid::Sheet) -> Option<String> + 'static) {
    session.local::<SheetUses>().0.update_value(|uses| uses.push(Box::new(says)));
}

/// The sentences for one sheet, in the order the views were installed.
pub fn sheet_uses(session: Session, sheet: calc_skin::grid::Sheet) -> Vec<String> {
    session.local::<SheetUses>().0.with_value(|uses| uses.iter().filter_map(|says| says(sheet)).collect())
}

/// The question before a sheet that holds something is deleted, in every view. The change waits for the answer, and
/// until then the window takes no other change, so the question stands in front of it.
pub fn mount_deletion(session: Session) -> impl IntoView {
    let asked = Memo::new(move |_| session.reviewed_deletion());
    move || asked.get().map(|(sheet, text)| {
        deletion_box(session, sheet, text)
    })
}

fn deletion_box(session: Session, sheet: calc_skin::grid::Sheet, text: String) -> impl IntoView {
    const DELETE: &str = "delete";
    let question = Signal::derive(move || {
        // A view may still have to ask the workbook, so its sentence can come a moment later.
        let uses = sheet_uses(session, sheet).into_iter().map(|says| (says, marks([("data-dnacalc", "delete-sheet-use")])));
        let button = |id: &str, caption: &str, mark| Button {
            id: id.into(), caption: caption.into(), marks: marks([("data-dnacalc", mark)]), ..Button::default()
        };
        Question {
            title: APPLICATION.into(),
            texts: std::iter::once((text.clone(), marks([("id", "dna-delete-text")]))).chain(uses).collect(),
            buttons: vec![button(DELETE, "Delete", "delete-sheet-yes"), button(CANCEL, "Cancel", "delete-sheet-no")],
            ..Question::default()
        }
    });
    let on_event = Callback::new(move |event| match event {
        Event::Pressed { id } if id == DELETE => {
            session.apply_review();
        }
        Event::Pressed { .. } => session.cancel(),
        _ => {}
    });
    alert_dialog("delete-sheet", "dna-delete", question, on_event, move || session.cancel())
}

/// A question of a view, with a button for each thing that can be done, and Cancel. `buttons` are names and captions, and
/// Enter presses the one at `default`. `chosen` gets the name, or `None` for Cancel and Escape. `texts` may read signals.
pub fn choose(
    place: &'static str,
    texts: impl Fn() -> Vec<String> + Send + Sync + 'static,
    buttons: Vec<(&'static str, String)>,
    default: usize,
    chosen: impl Fn(Option<&str>) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let question = Signal::derive(move || Question {
        title: APPLICATION.into(),
        texts: texts().into_iter().enumerate().map(|(at, text)| (text, if at == 0 { marks([("id", "dna-choose-text")]) } else { marks([]) })).collect(),
        buttons: buttons.iter().map(|(id, caption)| choice(*id, caption.clone())).chain([choice(CANCEL, "Cancel")]).collect(),
        default,
        ..Question::default()
    });
    let on_event = Callback::new(move |event| if let Event::Pressed { id } = event {
        chosen(Some(id.as_str()).filter(|id| *id != CANCEL));
    });
    alert_dialog(place, "dna-choose", question, on_event, move || chosen(None))
}

/// The name of every Cancel button.
pub(super) const CANCEL: &str = "cancel";

/// A question of the page's own, over everything else. `name` begins the ids of its title and text.
fn alert_dialog(
    place: &'static str,
    name: &'static str,
    question: Signal<Question>,
    on_event: Callback<Event>,
    dismiss: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let element = NodeRef::<leptos::html::Dialog>::new();
    super::show_modal(element);
    close_with_owner(element);
    let key = move |input: &KeyInput| {
        let escape = input.key == "Escape";
        if escape {
            dismiss();
        }
        escape
    };
    view! {
        <dialog class="dna-workbook-dialog dna-dialog dna-dialog-drawn dna-prompt" node_ref=element role="alertdialog" data-dnacalc=place
            aria-labelledby=format!("{name}-title") aria-describedby=format!("{name}-text")
            on:cancel=move |event: leptos::ev::Event| { event.prevent_default(); dismiss(); }
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                // The form has seen its own keys. This is for a key beside it.
                event.stop_propagation();
                if key(&crate::session::key_input(&event)) {
                    event.prevent_default();
                }
            }
            on:keyup=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()>
            <h2 id=format!("{name}-title")>{APPLICATION}</h2>
            {question::view(question, Handle::default(), on_event, key)}
        </dialog>
    }
}

/// The message box of an add-in whose command waits for it (`crate::addin_dialog`). `number` is `MsgBox`'s for the
/// buttons and the sign.
pub(crate) fn addin_message(text: String, number: i32, choose: impl Fn(i32) + Copy + Send + Sync + 'static) -> impl IntoView {
    let buttons = match number & 7 {
        1 => MsgBoxButtons::OkCancel,
        2 => MsgBoxButtons::AbortRetryIgnore,
        3 => MsgBoxButtons::YesNoCancel,
        4 => MsgBoxButtons::YesNo,
        5 => MsgBoxButtons::RetryCancel,
        _ => MsgBoxButtons::Ok,
    };
    let sign = match number & 0x70 {
        0x10 => Some(MsgBoxIcon::Critical),
        0x20 => Some(MsgBoxIcon::Question),
        0x30 => Some(MsgBoxIcon::Exclamation),
        0x40 => Some(MsgBoxIcon::Information),
        _ => None,
    };
    let question = Question {
        title: APPLICATION.into(),
        icon: sign.map(icon),
        texts: vec![(text, marks([("id", "dna-addin-message-text")]))],
        buttons: buttons.results().iter().map(|code| {
            let (caption, key) = button(*code);
            Button { key, ..choice(code.to_string(), caption) }
        }).collect(),
        ..Question::default()
    };
    let on_event = Callback::new(move |event| {
        if let Event::Pressed { id } = event
            && let Ok(code) = id.parse()
        {
            choose(code);
        }
    });
    alert_dialog("add-in-message", "dna-addin-message", Signal::stored(question), on_event, move || {
        if let Some(code) = dismissal(buttons) {
            choose(code);
        }
    })
}

/// Closing before the element goes returns the focus to what had it.
pub(crate) fn close_with_owner(element: NodeRef<leptos::html::Dialog>) {
    on_cleanup(move || {
        if let Some(dialog) = element.try_get_untracked().flatten() {
            dialog.close();
        }
    });
}

/// What a prompt shows and hears.
pub(super) struct Drawn<E, K> {
    pub(super) kind: &'static str,
    pub(super) position: Option<PromptPosition>,
    pub(super) question: Signal<Question>,
    pub(super) handle: Handle,
    pub(super) on_event: E,
    /// Whether it took a key that is neither Enter nor Escape.
    pub(super) key: K,
}

/// The modal element that every prompt shares. The question gets the prompt's error below its fields.
pub(super) fn frame(
    asked: Asked,
    drawn: Drawn<impl Fn(Event) + Send + Sync + 'static, impl Fn(&KeyInput) -> bool + Copy + Send + Sync + 'static>,
    dismiss: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let Drawn { kind, position, question, handle, on_event, key } = drawn;
    // A box that takes picked cells leaves the worksheet in reach.
    let picks = asked.kinds.is_some();
    if picks {
        super::show_docked(asked.element);
    } else {
        super::show_modal(asked.element);
    }
    close_with_owner(asked.element);
    let question = Signal::derive(move || {
        let mut question = question.get();
        question.after.extend(asked.error.get().map(|text| (text, marks([("role", "alert")]))));
        question
    });
    let key = move |pressed: &KeyInput| {
        if pressed.key == "Escape" {
            dismiss();
            return true;
        }
        key(pressed)
    };
    // Single properties: the page's policy allows no style attribute.
    let margin = position.map(|_| "0");
    let left = position.map(|position| format!("{}pt", position.left));
    let top = position.map(|position| format!("{}pt", position.top));
    view! {
        <dialog class="dna-workbook-dialog dna-dialog dna-dialog-drawn dna-prompt" class:dna-prompt-picks=picks node_ref=asked.element
            style:margin=margin style:inset-inline-start=left style:inset-block-start=top
            data-dnacalc="macro-prompt" data-prompt=kind data-surface=asked.id.0.to_string() data-dna-action-field
            aria-labelledby="dna-prompt-title" aria-describedby="dna-prompt-text"
            on:cancel=move |event: leptos::ev::Event| { event.prevent_default(); dismiss(); }
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                // The question owns the keyboard: the shell and the grid see none of its keys. The form has seen
                // its own; this is for a key beside it.
                event.stop_propagation();
                if !(event.is_composing() || event.ctrl_key() || event.meta_key()) && key(&crate::session::key_input(&event)) {
                    event.prevent_default();
                }
            }
            on:keyup=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()>
            {super::heading("dna-prompt-title", asked.element, move || question.with(|question| question.title.clone()))}
            {question::view(question, handle, Callback::new(on_event), key)}
        </dialog>
    }
}

/// The question's own text, which describes the dialog.
pub(super) fn asks(text: impl Into<String>) -> (String, Vec<(String, String)>) {
    (text.into(), marks([("id", "dna-prompt-text")]))
}

pub(super) fn choice(id: impl Into<String>, caption: impl Into<String>) -> Button {
    let id = id.into();
    Button { caption: caption.into(), marks: marks([("data-prompt-button", &id)]), id, ..Button::default() }
}

const HELP: &str = "help";

/// The Help button of a prompt given a help file: a page cannot open that file, so it names the topic.
fn add_help(question: &mut Question, topic: Option<&HelpTopic>, shown: bool) {
    let Some(HelpTopic { file, context }) = topic else { return };
    question.buttons.push(Button { id: HELP.into(), caption: "Help".into(), marks: marks([("data-prompt-help", "")]), ..Button::default() });
    if shown {
        question.after.push((format!("See topic {context} of {file}."), marks([("role", "status")])));
    }
}

/// A confirmation the host needs. Escape takes its last choice, which is always to stop.
fn alert_box(asked: Asked, Alert { text, choices, default, opens, .. }: Alert) -> impl IntoView {
    let opens = StoredValue::new(opens);
    let choose = move |code: i32| {
        if code == default && let Some(address) = opens.get_value() {
            super::open_page(&address);
        }
        asked.answer(SurfaceAnswer::Choice(code));
    };
    let stop = choices.last().map(|choice| choice.code);
    let question = Question {
        title: APPLICATION.into(),
        texts: vec![asks(text)],
        default: choices.iter().position(|choice| choice.code == default).unwrap_or_default(),
        buttons: choices.into_iter().map(|AlertChoice { code, label }| choice(code.to_string(), label)).collect(),
        ..Question::default()
    };
    let on_event = move |event| {
        if let Event::Pressed { id } = event
            && let Ok(code) = id.parse()
        {
            choose(code);
        }
    };
    let drawn = Drawn {
        kind: "alert", position: None, question: Signal::stored(question), handle: Handle::default(), on_event, key: |_: &KeyInput| false,
    };
    frame(asked, drawn, move || {
        if let Some(code) = stop {
            choose(code);
        }
    })
}

fn msg_box(
    asked: Asked,
    title: Option<String>,
    text: String,
    buttons: MsgBoxButtons,
    shown: Option<MsgBoxIcon>,
    default_button: u8,
    help: Option<HelpTopic>,
) -> impl IntoView {
    let choose = move |code: i32| asked.answer(SurfaceAnswer::Button(code));
    let default = usize::from(default_button.max(1)) - 1;
    let topic = RwSignal::new(false);
    let question = Signal::derive(move || {
        let mut question = Question {
            title: title.clone().unwrap_or_else(|| APPLICATION.into()),
            icon: shown.map(icon),
            texts: vec![asks(text.clone())],
            buttons: buttons.results().iter().map(|code| {
                let (caption, key) = button(*code);
                Button { key, ..choice(code.to_string(), caption) }
            }).collect(),
            default: if default < buttons.results().len() { default } else { 0 },
            ..Question::default()
        };
        add_help(&mut question, help.as_ref(), topic.get());
        question
    });
    let on_event = move |event| {
        let Event::Pressed { id } = event else { return };
        match id.parse() {
            Ok(code) => choose(code),
            Err(_) => topic.set(true),
        }
    };
    let key = move |input: &KeyInput| {
        let code = pressed(buttons, &input.key);
        if let Some(code) = code {
            choose(code);
        }
        code.is_some()
    };
    let drawn = Drawn { kind: "msgbox", position: None, question, handle: Handle::default(), on_event, key };
    frame(asked, drawn, move || {
        if let Some(code) = dismissal(buttons) {
            choose(code);
        }
    })
}

/// The message box over an `Application.InputBox` that did not take its entry. The entry stays, selected.
fn wrong_entry(asked: Asked, text: &'static str, handle: Handle) -> impl IntoView {
    let question = Question {
        title: APPLICATION.into(),
        texts: vec![(text.into(), marks([("id", "dna-entry-text")]))],
        buttons: vec![Button { id: "ok".into(), caption: "OK".into(), ..Button::default() }],
        ..Question::default()
    };
    let close = move || {
        asked.wrong.set(None);
        // Nothing behind an open modal dialog takes the focus, and this one goes first. A frame would be too long: what is
        // typed at once would stand behind the entry and not replace it.
        leptos::task::spawn_local(async move {
            leptos::task::tick().await;
            handle.choose_text(ENTRY);
        });
    };
    let on_event = Callback::new(move |event| if let Event::Pressed { .. } = event { close() });
    alert_dialog("entry-message", "dna-entry", Signal::stored(question), on_event, close)
}

fn input_box(
    asked: Asked,
    title: Option<String>,
    prompt: String,
    default: String,
    position: Option<PromptPosition>,
    help: Option<HelpTopic>,
    kinds: Option<u16>,
) -> impl IntoView {
    const OK: &str = "ok";
    let entry = RwSignal::new(default);
    let topic = RwSignal::new(false);
    let handle = Handle::default();
    let cancel = move || asked.answer(SurfaceAnswer::Cancelled);
    let keys = StoredValue::new(None::<crate::range_pick::PickKeys>);
    if let Some(mask) = kinds {
        let takes = if mask & 8 != 0 { super::Picks::Cells } else { super::Picks::Reference };
        keys.set_value(Some(crate::range_pick::start(asked.session, crate::range_pick::Taker {
            beside: false,
            inside: super::while_open(asked.element),
            takes: Box::new(move || Some((ENTRY.to_owned(), takes))),
            text: Box::new(move |_| Some(entry.get_untracked())),
            caret: Box::new(crate::range_pick::page_caret),
            put: Box::new(move |_, text, end| {
                entry.set(text);
                handle.put_caret(ENTRY, end);
            }),
            focus: Box::new(move || handle.focus(ENTRY)),
        })));
    }
    let question = Signal::derive(move || {
        let mut question = Question {
            title: title.clone().unwrap_or_else(|| APPLICATION.into()),
            texts: vec![asks(prompt.clone())],
            entry: Some(Field {
                value: Value::Text(entry.get()),
                marks: marks([("data-prompt-text", ""), ("aria-labelledby", "dna-prompt-text")]),
                ..Field::default()
            }),
            buttons: vec![choice(OK, "OK"), choice(CANCEL, "Cancel")],
            ..Question::default()
        };
        add_help(&mut question, help.as_ref(), topic.get());
        question
    });
    let on_event = move |event| match event {
        Event::Changed { value: Value::Text(text), .. } => entry.set(text),
        Event::Pressed { id } => match id.as_str() {
            OK => {
                let text = entry.get_untracked();
                asked.answer(SurfaceAnswer::Value(if kinds.is_some() { PromptValue::Entry(text) } else { PromptValue::Text(text) }));
            }
            CANCEL => cancel(),
            _ => topic.set(true),
        },
        _ => {}
    };
    let kind = if kinds.is_some() { "application-input" } else { "inputbox" };
    let key = move |input: &KeyInput| keys.get_value().is_some_and(|keys| keys.key(input));
    let drawn = Drawn { kind, position, question, handle, on_event, key };
    view! {
        {frame(asked, drawn, cancel)}
        {move || asked.wrong.get().map(|text| wrong_entry(asked, text, handle))}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn keys_answer_only_what_the_box_offers() {
        use MsgBoxButtons as B;
        assert_eq!([B::Ok, B::OkCancel, B::YesNoCancel, B::RetryCancel, B::YesNo, B::AbortRetryIgnore].map(dismissal),
            [Some(1), Some(2), Some(2), Some(2), None, None]);
        for buttons in [B::Ok, B::OkCancel, B::YesNoCancel, B::RetryCancel, B::YesNo, B::AbortRetryIgnore] {
            assert!(dismissal(buttons).is_none_or(|code| buttons.results().contains(&code)));
        }
        assert_eq!(pressed(B::YesNo, "y"), Some(6));
        assert_eq!(pressed(B::YesNoCancel, "N"), Some(7));
        assert_eq!(pressed(B::AbortRetryIgnore, "i"), Some(5));
        assert_eq!(pressed(B::OkCancel, "y"), None);
        assert_eq!(pressed(B::YesNo, "Yes"), None);
    }
}

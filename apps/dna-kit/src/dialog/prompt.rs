//! The questions a paused macro asks: VBA's MsgBox and InputBox (UI_PLAN U3.03, dc-6jmhe).
//!
//! The host owns the question and waits ([`calc_skin::SurfaceRequest`]); this draws the top one over whatever the
//! window shows and sends its one answer. The dialog is native and modal, so closing it gives the focus back to
//! where it was. A modal surface with no presenter here is answered as refused, so its caller never hangs.

use crate::Session;
use calc_skin::{
    Alert, AlertChoice, Capability, EntryFault, HelpTopic, MsgBoxButtons, MsgBoxIcon, Prompt, PromptPosition, PromptValue, Refusal, SurfaceAnswer,
    SurfaceBody, SurfaceFault, SurfaceId,
};
use leptos::prelude::*;

/// The title Excel gives a prompt without one is its own name.
const APPLICATION: &str = "DNA Calc";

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

fn icon(icon: MsgBoxIcon) -> (&'static str, &'static str, &'static str) {
    match icon {
        MsgBoxIcon::Critical => ("critical", "Error", "✕"),
        MsgBoxIcon::Question => ("question", "Question", "?"),
        MsgBoxIcon::Exclamation => ("exclamation", "Warning", "!"),
        MsgBoxIcon::Information => ("information", "Information", "i"),
    }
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
    let element = NodeRef::<leptos::html::Dialog>::new();
    super::show_modal(element);
    // Closing before the element goes returns the focus to what had it.
    on_cleanup(move || {
        if let Some(dialog) = element.try_get_untracked().flatten() {
            dialog.close();
        }
    });
    view! {
        <dialog class="dna-workbook-dialog dna-dialog dna-prompt" node_ref=element role="alertdialog" data-dnacalc="delete-sheet"
            aria-labelledby="dna-delete-title" aria-describedby="dna-delete-text"
            on:cancel=move |event: leptos::ev::Event| { event.prevent_default(); session.cancel(); }
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                event.stop_propagation();
                if event.key() == "Escape" {
                    event.prevent_default();
                    session.cancel();
                }
            }
            on:keyup=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()>
            <h2 id="dna-delete-title">{APPLICATION}</h2>
            <div id="dna-delete-text">
                <p>{text}</p>
                // A view may still have to ask the workbook, so its sentence can come a moment later.
                {move || sheet_uses(session, sheet).into_iter()
                    .map(|says| view! { <p data-dnacalc="delete-sheet-use">{says}</p> }).collect_view()}
            </div>
            <footer>
                <button type="button" autofocus data-default="" data-dnacalc="delete-sheet-yes"
                    on:click=move |_| session.apply_review()>"Delete"</button>
                <button type="button" data-dnacalc="delete-sheet-no" on:click=move |_| session.cancel()>"Cancel"</button>
            </footer>
        </dialog>
    }
}

/// The modal element both prompts share.
pub(super) fn frame(
    asked: Asked,
    kind: &'static str,
    title: Option<String>,
    position: Option<PromptPosition>,
    dismiss: impl Fn() + Copy + 'static,
    key: impl Fn(&str) -> bool + 'static,
    body: impl IntoView,
) -> impl IntoView {
    // A box that takes picked cells leaves the worksheet in reach.
    let picks = asked.kinds.is_some();
    if picks {
        super::show_docked(asked.element);
    } else {
        super::show_modal(asked.element);
    }
    // Closing before the element goes returns the focus to what had it.
    on_cleanup(move || {
        if let Some(dialog) = asked.element.try_get_untracked().flatten() {
            dialog.close();
        }
    });
    let place = position.map(|PromptPosition { left, top }| {
        format!("margin: 0; inset-inline-start: {left}pt; inset-block-start: {top}pt;")
    });
    view! {
        <dialog class="dna-workbook-dialog dna-dialog dna-prompt" class:dna-prompt-picks=picks node_ref=asked.element style=place
            data-dnacalc="macro-prompt" data-prompt=kind data-surface=asked.id.0.to_string() data-dna-action-field
            aria-labelledby="dna-prompt-title" aria-describedby="dna-prompt-text"
            on:cancel=move |event: leptos::ev::Event| { event.prevent_default(); dismiss(); }
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                // The question owns the keyboard: the shell and the grid see none of its keys.
                event.stop_propagation();
                if event.is_composing() || event.ctrl_key() || event.meta_key() {
                    return;
                }
                if event.key() == "Escape" {
                    event.prevent_default();
                    dismiss();
                } else if key(&event.key()) {
                    event.prevent_default();
                }
            }
            on:keyup=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()>
            <h2 id="dna-prompt-title">{title.unwrap_or_else(|| APPLICATION.into())}</h2>
            {body}
            {move || asked.error.get().map(|text| view! { <p class="dna-dialog-message" role="alert">{text}</p> })}
        </dialog>
    }
}

/// The Help button of a prompt given a help file: a page cannot open that file, so it names the topic.
fn help_button(topic: Option<HelpTopic>) -> impl IntoView {
    let shown = RwSignal::new(false);
    topic.map(|HelpTopic { file, context }| view! {
        <button type="button" data-prompt-help on:click=move |_| shown.set(true)>"Help"</button>
        {move || shown.get().then(|| view! {
            <p class="dna-dialog-status" role="status">{format!("See topic {context} of {file}.")}</p>
        })}
    })
}

/// A confirmation the host needs. Escape takes its last choice, which is always to stop.
fn alert_box(asked: Asked, Alert { text, choices, default, .. }: Alert) -> impl IntoView {
    let choose = move |code: i32| asked.answer(SurfaceAnswer::Choice(code));
    let stop = choices.last().map(|choice| choice.code);
    let dismiss = move || {
        if let Some(code) = stop {
            choose(code);
        }
    };
    let choices = choices.into_iter().map(|AlertChoice { code, label }| view! {
        <button type="button" data-prompt-button=code.to_string() autofocus=code == default
            data-default=(code == default).then_some("") on:click=move |_| choose(code)>{label}</button>
    }).collect_view();
    frame(asked, "alert", None, None, dismiss, |_| false, view! {
        <p id="dna-prompt-text">{text}</p>
        <footer>{choices}</footer>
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
    let dismiss = move || {
        if let Some(code) = dismissal(buttons) {
            choose(code);
        }
    };
    let key = move |key: &str| {
        let code = pressed(buttons, key);
        if let Some(code) = code {
            choose(code);
        }
        code.is_some()
    };
    let default = usize::from(default_button.max(1)) - 1;
    let default = if default < buttons.results().len() { default } else { 0 };
    let choices = buttons.results().iter().copied().enumerate().map(|(index, code)| {
        let (caption, key) = button(code);
        let (first, rest) = caption.split_at(usize::from(key.is_some()));
        view! {
            <button type="button" data-prompt-button=code.to_string() autofocus=index == default
                data-default=(index == default).then_some("") on:click=move |_| choose(code)>
                {(!first.is_empty()).then(|| view! { <u>{first}</u> })}{rest}
            </button>
        }
    }).collect_view();
    frame(asked, "msgbox", title, None, dismiss, key, view! {
        <div class="dna-prompt-body">
            {shown.map(icon).map(|(name, label, mark)| view! {
                <span class="dna-prompt-icon" data-prompt-icon=name role="img" aria-label=label>{mark}</span>
            })}
            <p id="dna-prompt-text">{text}</p>
        </div>
        <footer>{choices}{help_button(help)}</footer>
    })
}

/// The message box over an `Application.InputBox` that did not take its entry. The entry stays, selected.
fn wrong_entry(asked: Asked, text: &'static str, field: NodeRef<leptos::html::Input>) -> impl IntoView {
    let element = NodeRef::<leptos::html::Dialog>::new();
    super::show_modal(element);
    let close = move || {
        // Nothing behind an open modal dialog takes the focus.
        if let Some(dialog) = element.get_untracked() {
            dialog.close();
        }
        asked.wrong.set(None);
        if let Some(field) = field.get_untracked() {
            let _ = field.focus();
            field.select();
        }
    };
    view! {
        <dialog class="dna-workbook-dialog dna-dialog dna-prompt" node_ref=element role="alertdialog" data-dnacalc="entry-message"
            aria-labelledby="dna-entry-title" aria-describedby="dna-entry-text"
            on:cancel=move |event: leptos::ev::Event| { event.prevent_default(); close(); }
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                event.stop_propagation();
                if event.key() == "Escape" {
                    event.prevent_default();
                    close();
                }
            }>
            <h2 id="dna-entry-title">{APPLICATION}</h2>
            <p id="dna-entry-text">{text}</p>
            <footer><button type="button" autofocus data-default="" on:click=move |_| close()>"OK"</button></footer>
        </dialog>
    }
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
    let field = NodeRef::<leptos::html::Input>::new();
    // VBA shows the default selected, so typing replaces it.
    Effect::new(move |_| {
        if let Some(field) = field.get() {
            field.select();
        }
    });
    let cancel = move || asked.answer(SurfaceAnswer::Cancelled);
    let submit = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        if let Some(field) = field.get_untracked() {
            let text = field.value();
            asked.answer(SurfaceAnswer::Value(if kinds.is_some() { PromptValue::Entry(text) } else { PromptValue::Text(text) }));
        }
    };
    if let Some(mask) = kinds {
        crate::range_pick::start(asked.session, asked.element, move |reference| {
            if let Some(field) = field.get_untracked() {
                field.set_value(&if mask & 8 != 0 { reference } else { format!("={reference}") });
                let _ = field.focus();
            }
        });
    }
    let kind = if kinds.is_some() { "application-input" } else { "inputbox" };
    frame(asked, kind, title, position, cancel, |_| false, view! {
        <form on:submit=submit>
            <p id="dna-prompt-text">{prompt}</p>
            <input type="text" node_ref=field data-prompt-text aria-labelledby="dna-prompt-text" autofocus value=default/>
            {move || asked.wrong.get().map(|text| wrong_entry(asked, text, field))}
            <footer>
                <button type="submit" data-prompt-button="ok" data-default="">"OK"</button>
                <button type="button" data-prompt-button="cancel" on:click=move |_| cancel()>"Cancel"</button>
                {help_button(help)}
            </footer>
        </form>
    })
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

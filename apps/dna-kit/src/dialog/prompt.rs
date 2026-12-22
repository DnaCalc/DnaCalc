//! The questions a paused macro asks: VBA's MsgBox and InputBox (UI_PLAN U3.03, dc-6jmhe).
//!
//! The host owns the question and waits ([`calc_skin::SurfaceRequest`]); this draws the top one over whatever the
//! window shows and sends its one answer. The dialog is native and modal, so closing it gives the focus back to
//! where it was. A modal surface with no presenter here is answered as refused, so its caller never hangs.

use crate::Session;
use calc_skin::{
    Capability, HelpTopic, MsgBoxButtons, MsgBoxIcon, Prompt, PromptPosition, PromptValue, Refusal, SurfaceAnswer,
    SurfaceBody, SurfaceId,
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
struct Asked {
    session: Session,
    id: SurfaceId,
    element: NodeRef<leptos::html::Dialog>,
    error: RwSignal<Option<String>>,
}

impl Asked {
    fn answer(self, answer: SurfaceAnswer) {
        self.session.answer_surface(self.id, answer, move |sent| {
            if let Err(why) = sent {
                self.error.try_set(Some(crate::refusal_text(why)));
            }
        });
    }
}

/// The host's top modal question, drawn. The window mounts this once, over its views.
pub fn mount_prompts(session: Session) -> impl IntoView {
    let top = Memo::new(move |_| session.top_modal_surface());
    move || {
        let request = top.get()?;
        let asked = Asked { session, id: request.id, element: NodeRef::new(), error: RwSignal::new(None) };
        match request.body {
            SurfaceBody::Prompt(Prompt::MsgBox { title, text, buttons, icon, default_button, help }) => {
                Some(msg_box(asked, title, text, buttons, icon, default_button, help).into_any())
            }
            SurfaceBody::Prompt(Prompt::InputBox { title, prompt, default, position, help }) => {
                Some(input_box(asked, title, prompt, default, position, help).into_any())
            }
            _ => {
                asked.answer(SurfaceAnswer::Refused(Refusal::NotAvailableHere { capability: Capability::Vba, route: None }));
                None
            }
        }
    }
}

/// The modal element both prompts share.
fn frame(
    asked: Asked,
    kind: &'static str,
    title: Option<String>,
    position: Option<PromptPosition>,
    dismiss: impl Fn() + Copy + 'static,
    key: impl Fn(&str) -> bool + 'static,
    body: impl IntoView,
) -> impl IntoView {
    super::show_modal(asked.element);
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
        <dialog class="dna-workbook-dialog dna-dialog dna-prompt" node_ref=asked.element style=place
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

fn input_box(
    asked: Asked,
    title: Option<String>,
    prompt: String,
    default: String,
    position: Option<PromptPosition>,
    help: Option<HelpTopic>,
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
            asked.answer(SurfaceAnswer::Value(PromptValue::Text(field.value())));
        }
    };
    frame(asked, "inputbox", title, position, cancel, |_| false, view! {
        <form on:submit=submit>
            <p id="dna-prompt-text">{prompt}</p>
            <input type="text" node_ref=field data-prompt-text aria-labelledby="dna-prompt-text" autofocus value=default/>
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

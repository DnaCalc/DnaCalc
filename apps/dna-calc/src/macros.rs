use crate::{
    controller::Controller,
    wire::{MacroStatus, Reply, Request},
};
use leptos::prelude::*;

pub(crate) fn controls(controller: Controller) -> impl IntoView {
    let owner = RwSignal::new(None::<u64>);
    let entries = RwSignal::new(Vec::<String>::new());
    let selected = RwSignal::new(String::new());
    let status = RwSignal::new(String::new());
    let visible = move || owner.get() == Some(controller.generation.get());
    let enable = move || {
        controller
            .summary
            .with(|summary| summary.macros == MacroStatus::Enabled)
    };

    view! {
        <div class="dc-file-menu" hidden=move || controller.summary.with(|s| s.macros == MacroStatus::None)>
            <button type="button" data-dnacalc="macro-list-open" aria-expanded=move || visible().to_string()
                disabled=move || !enable() || controller.input_pending()
                on:click=move |_| {
                    let generation = controller.generation.get_untracked();
                    if owner.get_untracked() == Some(generation) {
                        owner.set(None);
                        return;
                    }
                    owner.set(Some(generation));
                    entries.set(Vec::new());
                    selected.set(String::new());
                    status.set("Loading macros…".into());
                    controller.ask_result(Request::VbaProcedures, move |reply| {
                        if owner.get_untracked() != Some(generation)
                            || controller.generation.get_untracked() != generation
                        {
                            return;
                        }
                        match reply {
                            Ok(Reply::VbaProcedures(procedures)) => {
                                if let Some(first) = procedures.first() {
                                    selected.set(first.clone());
                                    status.set(String::new());
                                } else {
                                    status.set("This workbook has no public macros that take no arguments.".into());
                                }
                                entries.set(procedures);
                            }
                            Err(reason) => status.set(reason),
                            _ => status.set("The workbook did not supply a macro list.".into()),
                        }
                    });
                }>
                "Macros"
            </button>
            <div class="dc-file-body" hidden=move || !visible()>
                <select aria-label="Workbook macros" size="6" data-dnacalc="macro-list"
                    hidden=move || entries.with(Vec::is_empty)
                    on:change=move |event| selected.set(event_target_value(&event))>
                    {move || entries.get().into_iter().map(|name| {
                        let value = name.clone();
                        let option = value.clone();
                        view! {
                            <option value=option prop:selected=move || selected.with(|entry| entry == &value)>
                                {name}
                            </option>
                        }
                    }).collect_view()}
                </select>
                <p role="status">{move || status.get()}</p>
                <button type="button" data-dnacalc="run-macro"
                    disabled=move || selected.with(String::is_empty) || !enable() || controller.input_pending()
                    on:click=move |_| {
                        if visible() {
                            owner.set(None);
                            controller.run_macro(selected.get_untracked());
                        }
                    }>
                    "Run"
                </button>
                <button type="button" on:click=move |_| owner.set(None)>"Close"</button>
            </div>
        </div>
    }
}

pub(crate) fn message_box(controller: Controller) -> impl IntoView {
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    Effect::new(move |_| {
        let pending = controller.msgbox.with(Option::is_some);
        if let Some(dialog) = dialog.get() {
            if pending && !dialog.open() {
                let _ = dialog.show_modal();
            } else if !pending && dialog.open() {
                dialog.close();
            }
        }
    });
    let answer = move |id, button| {
        if !controller.msgbox.with_untracked(|current| {
            current.as_ref().is_some_and(|prompt| prompt.id == id && prompt.buttons.contains(&button))
        }) {
            return;
        }
        controller.msgbox.set(None);
        controller.ask_result(Request::AnswerVbaMsgBox { id, button }, move |reply| {
            match reply {
                Ok(Reply::VbaMsgBoxAnswered) => {}
                Err(reason) => controller.say(reason, true),
                _ => controller.say("The workbook did not receive the message box answer", true),
            }
        });
    };
    view! {
        <dialog class="dc-replace" node_ref=dialog data-dnacalc="vba-msgbox" aria-label="VBA message"
            on:cancel=move |event: leptos::ev::Event| {
                event.prevent_default();
                if let Some(prompt) = controller.msgbox.get_untracked() {
                    answer(prompt.id, 2);
                }
            }>
            {move || controller.msgbox.get().map(|message| {
                let id = message.id;
                let buttons = message.buttons.into_iter().filter_map(|button| {
                    let label = match button {
                        1 => "OK",
                        2 => "Cancel",
                        3 => "Abort",
                        4 => "Retry",
                        5 => "Ignore",
                        6 => "Yes",
                        7 => "No",
                        _ => return None,
                    };
                    let default = message.default_button == Some(button);
                    Some(view! {
                        <button type="button" data-vba-choice=button autofocus=default on:click=move |_| answer(id, button)>
                            {label}
                        </button>
                    })
                }).collect_view();
                view! {
                    <p>{message.prompt}</p>
                    <div class="dc-dialog-actions">{buttons}</div>
                }
            })}
        </dialog>
    }
}

pub(crate) fn input_box(controller: Controller) -> impl IntoView {
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let field = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        let pending = controller.inputbox.with(Option::is_some);
        if let Some(dialog) = dialog.get() {
            if pending {
                if let Some(field) = field.get() {
                    if !dialog.open() {
                        let _ = dialog.show_modal();
                    }
                    field.select();
                }
            } else if dialog.open() {
                dialog.close();
            }
        }
    });
    let answer = move |id, text| {
        if !controller.inputbox.with_untracked(|current| {
            current.as_ref().is_some_and(|prompt| prompt.id == id)
        }) {
            return;
        }
        controller.inputbox.set(None);
        controller.ask_result(Request::AnswerVbaInputBox { id, text }, move |reply| {
            match reply {
                Ok(Reply::VbaInputBoxAnswered) => {}
                Err(reason) => controller.say(reason, true),
                _ => controller.say("The workbook did not receive the input box answer", true),
            }
        });
    };
    view! {
        <dialog class="dc-replace" node_ref=dialog data-dnacalc="vba-inputbox" aria-label="VBA input"
            on:cancel=move |event: leptos::ev::Event| {
                event.prevent_default();
                if let Some(prompt) = controller.inputbox.get_untracked() {
                    answer(prompt.id, None);
                }
            }>
            {move || controller.inputbox.get().map(|message| {
                let id = message.id;
                view! {
                    <form on:submit=move |event: leptos::ev::SubmitEvent| {
                        event.prevent_default();
                        if let Some(field) = field.get_untracked() {
                            answer(id, Some(field.value()));
                        }
                    }>
                        <label>
                            <span>{message.prompt}</span>
                            <input type="text" node_ref=field prop:value=message.default_text maxlength="255" autofocus/>
                        </label>
                        <div class="dc-dialog-actions">
                            <button type="submit">"OK"</button>
                            <button type="button" on:click=move |_| answer(id, None)>"Cancel"</button>
                        </div>
                    </form>
                }
            })}
        </dialog>
    }
}

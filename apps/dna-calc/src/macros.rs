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

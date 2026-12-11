//! Choose an add-in and see its registered functions. The desktop app and
//! `dnacalc serve` handle loading and unloading on the workbook owner thread.
use crate::{
    controller::{Controller, MacroSecurity},
    wire::{AddinFileCommand, AddinList, AddinRibbonAction, Reply, Request},
};
use leptos::prelude::*;

pub(crate) fn controls(
    controller: Controller,
) -> (
    impl IntoView,
    impl IntoView,
    impl FnOnce(Callback<()>) -> AnyView,
    impl FnOnce(Callback<()>) -> AnyView,
) {
    let list = RwSignal::new(AddinList::default());
    let status = RwSignal::new(String::new());
    let path = RwSignal::new(String::new());
    let vba_level = RwSignal::new(MacroSecurity::Guarded);
    let busy = RwSignal::new(false);
    // What the host loads now, asked once as the page starts.
    controller.ask_result(Request::Addins, move |reply| {
        if let Ok(Reply::Addins(next)) = reply {
            list.set(next);
        }
    });
    let send = move |request: Request, done: String| {
        busy.set(true);
        status.set("Working…".to_owned());
        controller.ask_result(request, move |reply| {
            busy.set(false);
            match reply {
                Ok(Reply::Addins(next)) => {
                    let cancelled = next.cancelled;
                    list.set(next);
                    if cancelled {
                        status.set("No add-in chosen; nothing changed.".to_owned());
                    } else {
                        status.set(done);
                        // The formula field completes and documents the functions loaded now.
                        controller.offer_defined_names();
                    }
                }
                Ok(other) => status.set(format!("Unexpected answer: {other:?}")),
                Err(message) => status.set(message),
            }
        });
    };
    let load_native = move |_| send(Request::LoadAddinNative, "Loaded.".to_owned());
    let load_path = move |_| {
        let typed = path.get_untracked().trim().trim_matches('"').to_owned();
        if typed.is_empty() {
            status.set("Type the local add-in path first.".to_owned());
            return;
        }
        let with_vba_level = is_vba_path(&typed) && list.with_untracked(|list| !list.vba_levels.is_empty());
        let request = if with_vba_level {
            Request::LoadVbaAddin { path: typed.clone(), level: vba_level.get_untracked() }
        } else {
            Request::LoadAddin { path: typed.clone() }
        };
        send(request, format!("Loaded {typed}."));
    };
    let native = move || list.with(|l| l.native);
    let with_server = move || list.with(|l| !l.vba_levels.is_empty());
    let can_load_path = move || native() || with_server();
    let vba_path = move || path.with(|path| is_vba_path(path.trim().trim_matches('"')));
    let file_picker = crate::app::native_file_picker();
    let ribbon_error = RwSignal::new(String::new());
    let run_ribbon = move |request, report_in_status: bool| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        ribbon_error.set(String::new());
        if matches!(request, Request::PressCommandBar { opening: Some(_), .. }) {
            list.update(|list| list.command_bar_popup = None);
        }
        controller.ask_result(request, move |reply| {
            busy.set(false);
            match reply {
                Ok(Reply::Addins(next)) => list.set(next),
                Err(message) if report_in_status => controller.say(message, true),
                Ok(other) => ribbon_error.set(format!("Unexpected answer: {other:?}")),
                Err(message) => ribbon_error.set(message),
            }
        });
    };
    let menu = view! {
        <details class="dc-file-menu dc-addin-menu" data-dnacalc="addin-menu">
            <summary data-dnacalc="addin-toggle">
                "Add-ins "
                <span data-dnacalc="addin-count">
                    {move || list.with(|l| format!("({} loaded)", l.loaded.len()))}
                </span>
            </summary>
            <div class="dc-file-body">
                <h2>"Add-ins"</h2>
                <p data-dnacalc="addin-browser-note" hidden=move || can_load_path() || list.with(|l| !l.loaded.is_empty())>
                    "To load add-ins, use the DNA Calc desktop app or open the page through dnacalc serve."
                </p>
                <p data-dnacalc="addin-native-note" hidden=move || vba_path() || list.with(|l| l.native_load_note.is_none())>
                    {move || list.with(|l| l.native_load_note.clone()).unwrap_or_default()}
                </p>
                <p hidden=!file_picker>
                    <button
                        type="button"
                        data-dnacalc="addin-load"
                        disabled=move || !native() || busy.get()
                        on:click=load_native
                    >
                        "Load add-in…"
                    </button>
                </p>
                <p>
                    <input
                        type="text"
                        data-dnacalc="addin-path"
                        aria-label="Add-in path"
                        placeholder="Local add-in path"
                        disabled=move || !can_load_path()
                        prop:value=move || path.get()
                        on:input=move |ev| path.set(event_target_value(&ev))
                    />
                    <label hidden=move || !with_server() || !vba_path()>
                        "Macro level "
                        <select
                            data-dnacalc="addin-vba-level"
                            prop:value=move || vba_level.get().key()
                            on:change=move |ev| {
                                if let Some(level) = MacroSecurity::parse(&event_target_value(&ev)) {
                                    vba_level.set(level);
                                }
                            }
                        >
                            {move || list.get().vba_levels.into_iter().map(|level| view! {
                                <option value=level.key()>{level.label()}</option>
                            }).collect_view()}
                        </select>
                    </label>
                    <button
                        type="button"
                        data-dnacalc="addin-load-path"
                        disabled=move || !(native() || (with_server() && vba_path())) || busy.get()
                        on:click=load_path
                    >
                        "Load path"
                    </button>
                </p>
                <p role="status" data-dnacalc="addin-status">
                    {move || status.get()}
                </p>
                <ul data-dnacalc="addins-loaded">
                    {move || {
                        list.get()
                            .loaded
                            .into_iter()
                            .map(|addin| {
                                let unload = addin.path.clone();
                                let pane_path = addin.path.clone();
                                let office = matches!(addin.kind.as_str(), "office-js" | "office-js-pane");
                                let pane = addin.kind == "office-js-pane";
                                let kind = if office { "Office.js".into() } else { addin.kind.clone() };
                                let functions = if addin.functions.is_empty() {
                                    "no worksheet functions".to_owned()
                                } else {
                                    addin.functions.join(", ")
                                };
                                let notes = if addin.notes.is_empty() {
                                    String::new()
                                } else {
                                    format!(" ({})", addin.notes.join("; "))
                                };
                                view! {
                                    <li data-dnacalc="addin-loaded" data-path=addin.path.clone()>
                                        <strong>{kind}</strong>
                                        " "
                                        {addin.path.clone()}
                                        " - "
                                        <span data-dnacalc="addin-functions">{functions}</span>
                                        {notes}
                                        " "
                                        <button
                                            type="button"
                                            data-dnacalc="addin-open-pane"
                                            hidden=!pane
                                            on:click=move |_| open_office_pane(&pane_path, status)
                                        >
                                            "Open pane"
                                        </button>
                                        <button
                                            type="button"
                                            data-dnacalc="addin-unload"
                                            hidden=office
                                            disabled=move || busy.get()
                                            on:click=move |_| {
                                                send(
                                                    Request::UnloadAddin {
                                                        path: unload.clone(),
                                                    },
                                                    format!("Unloaded {}.", unload),
                                                )
                                            }
                                        >
                                            "Unload"
                                        </button>
                                    </li>
                                }
                            })
                            .collect_view()
                    }}
                </ul>
            </div>
        </details>
    };
    let in_table = Memo::new(move |_| controller.table_view().is_some());
    let ribbon = crate::addin_ribbon::controls(controller, list, ribbon_error, in_table, move |request| {
        run_ribbon(request, false);
    });
    let worksheet_commands = move |close: Callback<()>| {
        crate::addin_ribbon::worksheet_controls(controller, list, move |request| {
            close.run(());
            run_ribbon(request, true);
        })
    };
    let file_commands = move |close: Callback<()>| {
        (move || list.with(|list| list.file_commands.clone()).into_iter().map(|command| {
            let AddinFileCommand { path, id, label, enabled, definitive } = command;
            let control = id.clone();
            view! {
                <button type="button" data-dnacalc="addin-file-button" data-control=id
                    disabled=move || !enabled || busy.get()
                    on:click=move |_| {
                        if definitive {
                            close.run(());
                        }
                        run_ribbon(Request::AddinRibbonAction {
                            path: path.clone(),
                            control: control.clone(),
                            action: AddinRibbonAction::Click,
                        }, true);
                    }>
                    {label}
                </button>
            }
        }).collect_view()).into_any()
    };
    (menu, ribbon, worksheet_commands, file_commands)
}

fn is_vba_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".xla") || lower.ends_with(".xlam")
}

fn open_office_pane(path: &str, status: RwSignal<String>) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let open = js_sys::Reflect::get(&js_sys::global(), &"__dnacalcOpenOfficePane".into())
            .ok()
            .and_then(|value| value.dyn_into::<js_sys::Function>().ok());
        if let Some(open) = open
            && open.call1(&wasm_bindgen::JsValue::UNDEFINED, &path.into()).is_ok()
        {
            return;
        }
    }
    let _ = path;
    status.set("The Office.js pane is unavailable.".into());
}

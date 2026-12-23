//! Tools > Add-ins: the add-ins of the program that runs the workbook, loaded and unloaded with their tick boxes.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch, refusal_text};
use calc_skin::{
    AddinCommand, AddinFeatures, AddinKind, AddinList, AddinOrigin, AddinState, AddinSummary, AddinWay, Operation,
    Refusal, query,
};
use leptos::prelude::*;

pub const OPEN: &str = "classic.add-ins";
const LIST: FieldId = "add-ins.list";
/// The most function names one line shows.
const NAMES: usize = 12;

pub(super) static FAMILY: Family = Family {
    id: "add-ins",
    command: OPEN,
    label: "Add-ins",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "add-ins",
        title: "Add-ins",
        accept: "",
        tabs: vec![Tab { id: "add-ins", label: "Add-ins", fields: vec![Field::new(LIST, "", Kind::Custom)] }],
    },
    begin: |session, _| {
        let local = session.local::<Local>();
        local.said.set(None);
        local.sending.set(false);
        local.watch.set(Some(session.watch(query::AddinsOf {})));
    },
    poll: |session, _, _: &mut State| match read(session) {
        Live::Ready(_) => Live::Ready(()),
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    },
    end: |session| {
        if let Some(watch) = session.local::<Local>().watch.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    custom: contents,
    commit: |_, _| Ok(Commit::Nothing),
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local {
    watch: RwSignal<Option<Watch<query::AddinsOf>>>,
    /// Why the program refused the last thing asked here.
    said: RwSignal<Option<String>>,
    /// A file is on its way to the program.
    sending: RwSignal<bool>,
}

fn read(session: Session) -> Live<AddinList> {
    match session.local::<Local>().watch.get().map(|watch| session.read(watch)) {
        Some(Live::Ready(answer)) => Live::Ready(answer.body),
        Some(Live::Refused(reason)) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn answer(session: Session, done: Result<(), Refusal>) {
    session.local::<Local>().said.set(done.err().map(refusal_text));
}

pub(crate) fn ask(session: Session, command: AddinCommand) {
    session.local::<Local>().said.set(None);
    session.operate_then(Operation::Addin(command), None, move |done| answer(session, done.map(drop)));
}

/// Give the program the file a person chose.
pub(crate) fn send(session: Session, name: String, bytes: Vec<u8>) {
    let local = session.local::<Local>();
    local.said.set(None);
    local.sending.set(true);
    session.offer_addin(name, bytes, move |done| {
        local.sending.set(false);
        answer(session, done);
    });
}

fn kind(kind: AddinKind) -> &'static str {
    match kind {
        AddinKind::Xll => "XLL",
        AddinKind::Vba => "VBA add-in",
        AddinKind::Com => "COM add-in",
        AddinKind::Office => "Office Add-in",
    }
}

fn state(state: AddinState) -> &'static str {
    match state {
        AddinState::NotLoaded => "not loaded",
        AddinState::Held => "waits for your approval",
        AddinState::Loading => "loading…",
        AddinState::Loaded => "loaded",
        AddinState::Unloading => "unloading…",
        AddinState::Failed => "could not be loaded",
    }
}

/// `Functions: TWICE, QUARTER`, with the number of those it leaves out.
fn functions(features: &AddinFeatures) -> Option<String> {
    if features.function_count == 0 {
        return None;
    }
    let mut line = format!("Functions: {}", features.functions.iter().take(NAMES).cloned().collect::<Vec<_>>().join(", "));
    match features.function_count.saturating_sub(NAMES) {
        0 => {}
        more => line.push_str(&format!(" and {more} more")),
    }
    Some(line)
}

fn is_moving(state: AddinState) -> bool {
    matches!(state, AddinState::Loading | AddinState::Unloading)
}

fn line(session: Session, list: Memo<AddinList>, id: String) -> impl IntoView {
    let found = {
        let id = id.clone();
        Memo::new(move |_| list.with(|list| list.addins.iter().find(|addin| addin.id == id).cloned()))
    };
    let of = move |what: fn(&AddinSummary) -> Option<String>| move || found.with(|addin| addin.as_ref().and_then(what));
    let now = move || found.with(|addin| addin.as_ref().map_or(AddinState::NotLoaded, |addin| addin.state));
    let id = StoredValue::new(id);
    let removable = move || {
        found.with(|addin| {
            addin.as_ref().is_some_and(|addin| {
                matches!(addin.origin, AddinOrigin::File | AddinOrigin::Page)
                    && !matches!(addin.state, AddinState::Loaded | AddinState::Loading | AddinState::Unloading)
            })
        })
    };
    view! {
        <li data-add-in=of(|addin| Some(addin.label.clone())) data-state=move || format!("{:?}", now())>
            <label>
                <input type="checkbox" data-dnacalc="add-in-loaded"
                    prop:checked=move || matches!(now(), AddinState::Loaded | AddinState::Loading)
                    disabled=move || is_moving(now())
                    on:click=move |event| {
                        // The box follows the program's answer, not the click.
                        event.prevent_default();
                        let id = id.get_value();
                        ask(session, match now() {
                            AddinState::Loaded => AddinCommand::Unload { id },
                            _ => AddinCommand::Load { id, approved: false },
                        });
                    }/>
                <span>{of(|addin| Some(addin.label.clone()))}</span>
            </label>
            <span class="dna-add-in-state">
                {of(|addin| Some(format!("{}, {}", kind(addin.kind), state(addin.state))))}
            </span>
            <button type="button" data-dnacalc="add-in-remove" disabled=move || !removable()
                style:visibility=move || if removable() { "visible" } else { "hidden" }
                on:click=move |_| ask(session, AddinCommand::Remove { id: id.get_value() })>"Remove"</button>
            <p class="dna-add-in-place">{of(|addin| Some(addin.place.clone()))}</p>
            {move || of(|addin| functions(&addin.features))().map(|text| view! { <p>{text}</p> })}
            {move || found.with(|addin| addin.as_ref().map(|addin| addin.features.commands.clone())).unwrap_or_default()
                .into_iter().map(|command| {
                    // An Office Add-in's own label says what its button does.
                    let office = found.with(|addin| addin.as_ref().is_some_and(|addin| addin.kind == AddinKind::Office));
                    let label = if office { command.clone() } else { format!("Run {command}") };
                    view! {
                        <button type="button" data-dnacalc="add-in-run" data-command=command.clone()
                            on:click=move |_| ask(session, AddinCommand::Run { id: id.get_value(), command: command.clone() })>
                            {label}
                        </button>
                    }
                }).collect_view()}
            {move || of(|addin| addin.approval.clone())().map(|text| view! {
                <p class="dna-add-in-approval">
                    {text}" "
                    <button type="button" data-dnacalc="add-in-approve"
                        on:click=move |_| ask(session, AddinCommand::Load { id: id.get_value(), approved: true })>
                        "Load it"
                    </button>
                </p>
            })}
            {move || of(|addin| addin.error.clone())().map(|text| view! { <p role="alert" class="dna-page-error">{text}</p> })}
            {move || found.with(|addin| addin.as_ref().map(|addin| addin.notes.clone())).unwrap_or_default().into_iter()
                .map(|note| view! { <p>{note}</p> }).collect_view()}
        </li>
    }
}

fn contents(session: Session, _: FieldId) -> AnyView {
    let local = session.local::<Local>();
    let list = Memo::new(move |before: Option<&AddinList>| match read(session) {
        Live::Ready(list) => list,
        _ => before.cloned().unwrap_or_default(),
    });
    let ids = move || list.with(|list| list.addins.iter().map(|addin| addin.id.clone()).collect::<Vec<_>>());
    let has = move |way: AddinWay| list.with(|list| list.routes.iter().any(|route| route.way == way));
    let input = NodeRef::<leptos::html::Input>::new();
    let refused = move || {
        list.with(|list| {
            list.routes
                .iter()
                .filter_map(|route| match &route.way {
                    AddinWay::Refused { reason } => Some(reason.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    };
    view! {
        <div class="dna-add-ins">
            <Show when=move || list.with(|list| list.addins.is_empty())>
                <p>"No add-ins yet. Browse for one to use its functions in your workbooks."</p>
            </Show>
            <ul data-dnacalc="add-ins"><For each=ids key=Clone::clone children=move |id| line(session, list, id)/></ul>
            // XLLs are on offer too, so that choosing one says why a page cannot run it.
            <input type="file" hidden=true accept=".xlam,.xla,.xll,.zip,.wasm" node_ref=input data-dnacalc="add-in-file"
                on:change=move |event| crate::files::read(session, &event, move |read| match read {
                    Ok(files) => for (name, bytes) in files { send(session, name, bytes) },
                    Err(why) => local.said.set(Some(why)),
                })/>
            <button type="button" data-dnacalc="add-in-browse"
                disabled=move || local.sending.get() || !(has(AddinWay::Browse) || has(AddinWay::Send))
                on:click=move |_| if has(AddinWay::Browse) {
                    ask(session, AddinCommand::Browse);
                } else if let Some(input) = input.get_untracked() {
                    input.click();
                }>"Browse…"</button>
            <p role="status" data-dnacalc="add-ins-notice">
                {move || local.said.get().or_else(|| list.with(|list| list.notice.clone()))}
            </p>
            <ul class="dna-add-ins-refused">
                {move || refused().into_iter().map(|why| view! { <li>{why}</li> }).collect_view()}
            </ul>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn a_long_function_list_is_cut_and_counted() {
        let names = |count: usize| (0..count).map(|index| format!("F{index:03}")).collect::<Vec<_>>();
        assert_eq!(functions(&AddinFeatures::of(names(0), false)), None);
        assert_eq!(functions(&AddinFeatures::of(names(2), false)).as_deref(), Some("Functions: F000, F001"));
        let long = functions(&AddinFeatures::of(names(300), false)).unwrap();
        assert!(long.starts_with("Functions: F000, ") && long.ends_with("F011 and 288 more"), "{long}");
    }
}

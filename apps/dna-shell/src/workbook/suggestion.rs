//! The views a workbook suggests: what they are, before anything moves, and what to do with them.

use calc_skin::ViewId;
use dna_kit::arrange::suggest::{self, Offer};
use dna_kit::commands::{Args, CommandId, Invocation};
use dna_kit::{Session, ViewCommand};
use dna_skin_runtime::suggestion::Suggestion;
use leptos::prelude::*;
use serde_json::json;

use super::command_button;

const TRY: &str = "arrange.try-suggestion";
const DISCARD: &str = "arrange.discard-suggestion";
const KEEP_ME: &str = "arrange.keep-suggestion-for-me";
const KEEP_FILE: &str = "arrange.keep-suggestion-for-file";
const RENAME: &str = "arrange.rename-suggested-view";
const AGAIN: &str = "arrange.offer-suggestion-again";
const SUGGEST: &str = "arrange.suggest-my-views";
const WITHDRAW: &str = "arrange.withdraw-suggestion";

pub(super) fn commands(session: Session) -> Vec<ViewCommand> {
    let name = |invocation: &Invocation, member: &str| {
        invocation.args.get(member).and_then(serde_json::Value::as_str).map(|id| ViewId(id.trim().to_owned())).ok_or("Name the view and its new ID")
    };
    vec![
        ViewCommand::global(TRY, "Try on the workbook's views", &[], move |_| suggest::try_offer(session)).when("!editing"),
        ViewCommand::global(DISCARD, "Discard the suggested views", &[], move |_| {
            suggest::discard(session);
            Ok(())
        }),
        ViewCommand::global(KEEP_ME, "Keep the suggested views for me", &[], move |_| suggest::keep_for_me(session)).when("!editing"),
        ViewCommand::global(KEEP_FILE, "Keep the suggested views for the file", &[], move |_| suggest::keep_for_file(session))
            .when("!editing && writable"),
        ViewCommand::global(RENAME, "Give a suggested view another ID", &[], move |invocation| {
            suggest::rename(session, &name(invocation, "view")?, &name(invocation, "id")?)
        })
        .args(Args::Schema(json!({
            "type": "object", "additionalProperties": false, "required": ["view", "id"],
            "properties": { "view": { "type": "string" }, "id": { "type": "string" } },
        }))),
        ViewCommand::global(AGAIN, "Show the workbook's suggested views again", &[], move |_| suggest::offer_again(session)),
        ViewCommand::global(SUGGEST, "Suggest my views with this workbook", &[], move |_| suggest::suggest(session))
            .when("!editing && writable"),
        ViewCommand::global(WITHDRAW, "Stop suggesting views with this workbook", &[], move |_| suggest::withdraw(session))
            .when("!editing && writable"),
    ]
}

/// Ends a trial on Escape. An offer waits for its own button.
pub(super) fn escape(session: Session) -> bool {
    let trying = untrack(|| suggest::trial(session)).is_some() && untrack(|| session.copy_mark()).is_none();
    if trying {
        suggest::discard(session);
    }
    trying
}

fn titles(session: Session, suggestion: &Suggestion) -> (String, String) {
    let title = |id: &ViewId| match suggestion.views.iter().find(|view| view.id == *id) {
        Some(view) => view.name.clone(),
        None => session.view_title(id),
    };
    let views = suggestion.arrangement.views.iter().map(title).collect::<Vec<_>>().join(", ");
    (title(&suggestion.arrangement.first), views)
}

pub(super) fn probe(session: Session) -> serde_json::Value {
    let trial = suggest::trial(session);
    match suggest::offer(session) {
        Some(Ok(offer)) => json!({
            "first": offer.suggestion.arrangement.first.0,
            "views": offer.suggestion.arrangement.views,
            "missing": offer.missing,
            "clashes": offer.clashes.iter().map(|(id, _)| &id.0).collect::<Vec<_>>(),
            "keys": offer.keys,
            "can_try": offer.can_try,
        }),
        Some(Err(reason)) => json!({ "refused": reason }),
        None => json!({ "trying": trial.map(|trial| trial.suggestion.arrangement.first.0) }),
    }
}

/// Says what the workbook suggests, and what is being tried on, below the title.
pub(super) fn bar(session: Session) -> impl IntoView {
    let offer = Memo::new(move |_| suggest::offer(session));
    let trial = Memo::new(move |_| suggest::trial(session));
    let offered = move || offer.get().map(|offer| match offer {
        Ok(offer) => offered(session, offer),
        Err(reason) => view! {
            <aside class="dna-recovery" role="status" data-dnacalc="view-suggestion">
                <span>"This workbook suggests views that cannot be used. "{reason}</span>
                {command_button(session, DISCARD, "Dismiss")}
            </aside>
        }.into_any(),
    });
    let trying = move || trial.get().map(|trial| {
        let (first, views) = titles(session, &trial.suggestion);
        view! {
            <aside class="dna-recovery" role="status" data-dnacalc="view-trial">
                <span>
                    <strong>{format!("Trying on {first}")}</strong>
                    {format!(" with {views}. No cell, formula or name changes.")}
                    {trial.in_file.then_some(" The workbook now suggests these views.")}
                    {lines(trial.suggestion.missing)}
                </span>
                {command_button(session, KEEP_ME, "Keep for me")}
                {(!trial.in_file).then(|| command_button(session, KEEP_FILE, "Suggest with the file"))}
                {command_button(session, DISCARD, "Discard")}
            </aside>
        }.into_any()
    });
    view! { {offered} {trying} }
}

/// What cannot come along, one line each.
fn lines(missing: Vec<String>) -> Option<impl IntoView> {
    (!missing.is_empty()).then(|| view! {
        <ul>{missing.into_iter().map(|line| view! { <li>{line}</li> }).collect_view()}</ul>
    })
}

fn offered(session: Session, offer: Offer) -> AnyView {
    let (first, views) = titles(session, &offer.suggestion);
    let keys = match offer.keys {
        0 => String::new(),
        1 => " They set 1 key of their own.".to_owned(),
        keys => format!(" They set {keys} keys of their own."),
    };
    let can_try = offer.can_try;
    view! {
        <aside class="dna-recovery" role="status" data-dnacalc="view-suggestion">
            <span>
                <strong>{format!("This workbook suggests {first}")}</strong>
                {format!(". The window would offer {views}.{keys}")}
                {lines(offer.missing)}
            </span>
            {offer.clashes.into_iter().map(|(id, free)| new_id(session, id, free)).collect_view()}
            {can_try.then(|| command_button(session, TRY, "Try on"))}
            {command_button(session, DISCARD, "Dismiss")}
        </aside>
    }.into_any()
}

/// A view of the workbook has the ID of another one here: it gets a new ID before it can be tried.
fn new_id(session: Session, view: ViewId, free: ViewId) -> impl IntoView {
    let input = NodeRef::<leptos::html::Input>::new();
    let label = format!("You have another view with the ID {}. New ID for the workbook's view ", view.0);
    view! {
        <form on:submit=move |event: leptos::ev::SubmitEvent| {
            event.prevent_default();
            if let Some(input) = input.get() {
                let _ = session.run(&Invocation {
                    command: CommandId::new(RENAME), args: json!({ "view": view.0, "id": input.value() }),
                });
            }
        }>
            <label>{label}<input node_ref=input required value=free.0/></label>
            <button type="submit" data-command=RENAME>"Use this ID"</button>
        </form>
    }
}

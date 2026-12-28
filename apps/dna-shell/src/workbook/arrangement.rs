//! What the shell says of the arrangement: the views to choose from, settings that are not saved, and the
//! screen of a window that nothing can open in.

use calc_skin::ViewId;
use dna_kit::{Session, ViewCommand, arrange};
use dna_skin_runtime::workspace::{Condition, is_grid};
use leptos::prelude::*;

const REPAIR: &str = "arrange.repair-settings";
const RESET: &str = "arrange.reset-settings";
const SAVE: &str = "arrange.save-settings";
const KEEP_MINE: &str = "arrange.keep-mine";
const RELOAD: &str = "arrange.reload-settings";
const DISMISS: &str = "arrange.dismiss";
const RETRY: &str = "arrange.retry";
const CLOSE: &str = "arrange.close-window";

/// What the last repair or reset did.
#[derive(Clone, Copy, Default)]
struct Outcome(RwSignal<Option<String>>);

pub(super) fn commands(session: Session) -> Vec<ViewCommand> {
    let outcome = session.local::<Outcome>().0;
    vec![
        ViewCommand::global(arrange::grid::MENUS, "Menus and toolbars instead of the ribbon", &[], move |_| arrange::grid::switch(session)),
        ViewCommand::global(REPAIR, "Repair my saved views", &[], move |_| {
            let lost = arrange::repair(session)?;
            outcome.set(Some(match lost.as_slice() {
                [] => "Your saved views are repaired. Nothing was lost.".into(),
                lost => format!("Your saved views are repaired. Left out: {}", lost.join("; ")),
            }));
            Ok(())
        }),
        ViewCommand::global(RESET, "Reset my saved views", &[], move |_| {
            arrange::reset(session)?;
            outcome.set(Some("Your saved views are reset.".into()));
            Ok(())
        }),
        ViewCommand::global(SAVE, "Save my views again", &[], move |_| arrange::save(session, false)),
        ViewCommand::global(KEEP_MINE, "Save my views over another window's", &[], move |_| arrange::save(session, true)),
        ViewCommand::global(RELOAD, "Use the saved views", &[], move |_| arrange::reload(session)),
        ViewCommand::global(DISMISS, "Dismiss the note on saved views", &[], move |_| {
            outcome.set(None);
            Ok(())
        }),
        ViewCommand::global(RETRY, "Try to open the window again", &[], move |_| {
            arrange::reload(session)?;
            // The installation's own statement is read when the page starts.
            #[cfg(target_arch = "wasm32")]
            if session.arrangement().is_some_and(|now| now.resolved.first.is_none()) {
                window().location().reload().map_err(|_| "The page could not start again")?;
            }
            Ok(())
        }),
        ViewCommand::global(CLOSE, "Close the window", &[], move |_| {
            arrange::closer(session).ok_or("Close this browser tab")?();
            Ok(())
        }),
    ]
}

/// The views to switch between, in the arrangement's order. The Grid is there once, with the look it has.
pub(super) fn choices(session: Session) -> Vec<ViewId> {
    let Some(now) = session.arrangement().filter(|now| now.resolved.can_switch) else { return Vec::new() };
    let grid = now.both_looks().then(|| arrange::grid::look(session));
    now.resolved.stages()
        .filter_map(|id| match &grid {
            Some(look) if is_grid(id) => (id.0 == calc_skin::Arrangement::CLASSIC).then(|| look.clone()),
            _ => Some(id.clone()),
        })
        .collect()
}

/// Nothing may open in this window.
pub(super) fn closed(session: Session) -> bool {
    session.arrangement().is_some_and(|now| now.resolved.first.is_none())
}

pub(super) fn probe(session: Session) -> serde_json::Value {
    let (condition, unsaved) = arrange::condition(session);
    let now = session.arrangement();
    serde_json::json!({
        "source": now.as_ref().map(|now| format!("{:?}", now.source).to_lowercase()),
        "views": now.as_ref().map(|now| now.resolved.stages().map(|id| id.0.clone()).collect::<Vec<_>>()),
        "tools": now.as_ref().map(|now| now.resolved.tools.clone()),
        "first": now.as_ref().and_then(|now| now.resolved.first.as_ref().map(|id| id.0.clone())),
        "switch": now.as_ref().is_some_and(|now| now.resolved.can_switch),
        "configure": now.as_ref().is_some_and(|now| now.resolved.can_configure),
        "locked": now.as_ref().is_some_and(|now| now.resolved.locked),
        "notes": now.map(|now| now.notes),
        "settings": match condition {
            Condition::Saved => "saved",
            Condition::Unreadable(_) => "unreadable",
            Condition::Unavailable(_) => "unavailable",
            Condition::Conflict => "conflict",
        },
        "unsaved": unsaved,
    })
}

fn button(session: Session, command: &'static str, label: &'static str) -> impl IntoView {
    view! { <button type="button" data-command=command on:click=move |_| { let _ = session.command(command); }>{label}</button> }
}

/// Says when the person's saved views could not be read or saved, and offers what can be done.
pub(super) fn bar(session: Session) -> impl IntoView {
    let outcome = session.local::<Outcome>().0;
    let trouble = Memo::new(move |_| {
        let (condition, unsaved) = arrange::condition(session);
        // A window that an installation holds does not follow the person's settings.
        let held = session.arrangement().is_some_and(|now| now.resolved.locked);
        (!held && condition != Condition::Saved).then_some((condition, unsaved))
    });
    let said = move || trouble.get().map(|(condition, unsaved)| {
        let (text, offers) = match condition {
            Condition::Saved => return ().into_any(),
            Condition::Unreadable(unread) if unread.newer => (
                format!("Your saved views are not used. {}", unread.reason),
                view! { {button(session, RESET, "Reset")} }.into_any(),
            ),
            Condition::Unreadable(unread) => (
                format!("Your saved views could not be read. {}", unread.reason),
                view! { {button(session, REPAIR, "Repair")} {button(session, RESET, "Reset")} }.into_any(),
            ),
            Condition::Unavailable(reason) if unsaved => (
                format!("Your change to the views holds in this window only. {reason}"),
                view! { {button(session, SAVE, "Save again")} }.into_any(),
            ),
            Condition::Unavailable(reason) => (
                format!("Your saved views could not be read. {reason}"),
                view! { {button(session, RELOAD, "Try again")} }.into_any(),
            ),
            Condition::Conflict => (
                "Another window changed your saved views. The change you made here is not saved.".into(),
                view! { {button(session, KEEP_MINE, "Keep mine")} {button(session, RELOAD, "Use the saved views")} }.into_any(),
            ),
        };
        view! { <div class="dna-recovery" role="status" data-dnacalc="settings-bar"><span>{text}</span>{offers}</div> }.into_any()
    });
    let done = move || outcome.get().map(|text| view! {
        <div class="dna-recovery" role="status" data-dnacalc="settings-outcome">
            <span>{text}</span>
            {button(session, DISMISS, "Dismiss")}
        </div>
    });
    view! { {said} {done} }
}

/// The whole of a window that has no view to open: why, and what can be done.
pub(super) fn nothing_opens(session: Session) -> AnyView {
    let notes = session.arrangement().map(|now| now.notes).unwrap_or_default();
    let close = arrange::closer(session).map(|_| button(session, CLOSE, "Close"));
    view! {
        <section class="dna-book-declined" role="alert" data-dnacalc="nothing-opens">
            <h1>"No view can open in this window"</h1>
            <p>"The installation decides what this window shows, and nothing it allows can open here."</p>
            <ul>{notes.into_iter().map(|note| view! { <li>{note}</li> }).collect_view()}</ul>
            {button(session, RETRY, "Try again")}
            {close}
        </section>
    }.into_any()
}

//! Durable recovery: the offer to restore what an earlier session left, and the replay.
//!
//! A session writes a crash-recovery journal ([`dna_skin_runtime::journal`]) to the store its
//! host gives it. When a session starts and finds the journal of one that ended abnormally, or
//! when its own workbook service stops, a bar that covers no cell offers Restore, Inspect diff
//! and Discard. Restore replays the committed steps once, in order, onto the workbook they were
//! made on, and puts uncommitted text back as held drafts. It never applies a draft.

use crate::{Seam, Session, ViewCommand, refusal_text};
use calc_skin::{Revision, Stamp};
use dna_skin_runtime::journal::{self, Base, JournalStore, Outcome, Planned, Recovered, Slot, Step};
use leptos::prelude::*;
use std::collections::VecDeque;
use std::rc::Rc;

pub const RESTORE: &str = "recovery.restore";
pub const INSPECT: &str = "recovery.inspect";
pub const DISCARD: &str = "recovery.discard";
pub const DISMISS: &str = "recovery.dismiss";

#[derive(Clone, Copy, Default)]
struct State {
    recovered: RwSignal<Option<Recovered>>,
    /// The workbook service of this session stopped: nothing more can be sent to it.
    stopped: RwSignal<bool>,
    inspecting: RwSignal<bool>,
    busy: RwSignal<bool>,
    /// What the last restore did, or why it could not start.
    outcome: RwSignal<Option<String>>,
    /// This start was asked for by Restore: the replay begins without another click.
    auto: RwSignal<bool>,
}

/// Gives the session its journal store and offers what the session before it left.
pub fn attach(session: Session, store: Rc<dyn JournalStore>) {
    let state = session.local::<State>();
    let asked = store.take_restart();
    let recovered = session.attach_journal(store);
    state.auto.set(asked && recovered.is_some());
    state.recovered.set(recovered);
}

/// The session's workbook service stopped. What the session had committed is offered at once.
pub fn engine_stopped(session: Session) {
    let state = session.local::<State>();
    if state.stopped.get_untracked() {
        return;
    }
    state.stopped.set(true);
    if let Some(store) = session.journal_store()
        && let Some(recovered) = journal::park(store.as_ref())
    {
        state.recovered.set(Some(recovered));
    }
}

/// Starts the replay a restart was made for, once the workbook is there.
pub fn poll(session: Session) {
    let state = session.local::<State>();
    if state.auto.get() && session.stamp().is_some() && !state.busy.get_untracked() {
        state.auto.set(false);
        if let Err(reason) = restore(session) {
            state.outcome.set(Some(reason));
        }
    }
}

/// The offer's text, when there is one.
pub fn offer(session: Session) -> Option<String> {
    let state = session.local::<State>();
    let stopped = state.stopped.get();
    state.recovered.with(|recovered| {
        recovered.as_ref().map(|recovered| {
            let summary = recovered.summary();
            if stopped { format!("The workbook engine stopped. {summary}") } else { summary }
        })
    })
}

pub fn restore(session: Session) -> Result<(), String> {
    let state = session.local::<State>();
    let recovered = state.recovered.get_untracked().ok_or("There is nothing to restore.")?;
    if state.busy.get_untracked() {
        return Err("The restore is already running.".into());
    }
    let store = session.journal_store().ok_or("This session keeps no recovery journal.")?;
    let stamp = session.stamp();
    // The steps replay exactly only onto the workbook they were made on: the blank workbook a
    // session starts with, or the file, opened again. A session that has work of its own
    // starts again first.
    let untouched = !state.stopped.get_untracked()
        && session.journal_pristine()
        && session.edit().is_none()
        && matches!(session.seam(), Seam::Idle)
        && stamp.is_some_and(|stamp| matches!(recovered.base, Base::File { .. }) || stamp.model == Revision(0));
    let Some(stamp) = stamp.filter(|_| untouched) else {
        let _ = store.set_text(Slot::Current, None);
        if store.restart() {
            return Ok(());
        }
        return Err("This session already has changes. Reload the page, then choose Restore.".into());
    };
    state.busy.set(true);
    state.inspecting.set(false);
    state.outcome.set(None);
    match recovered.base.clone() {
        Base::Blank => play(session, recovered, stamp),
        Base::File { name, key, .. } => store.base(&key, Box::new(move |bytes| match bytes {
            Some(bytes) => session.reopen(name, bytes, move |opened| match opened {
                Ok(stamp) => play(session, recovered, stamp),
                Err(reason) => finish(session, &recovered, None, 0, Some(refusal_text(reason))),
            }),
            None => finish(session, &recovered, None, 0, Some("the opened workbook was not kept with the journal".into())),
        })),
    }
    Ok(())
}

fn play(session: Session, recovered: Recovered, now: Stamp) {
    let plan: VecDeque<Planned> = recovered.plan(now).into();
    advance(session, Rc::new(recovered), now, plan, 0);
}

fn advance(session: Session, recovered: Rc<Recovered>, now: Stamp, mut plan: VecDeque<Planned>, done: usize) {
    let Some(next) = plan.pop_front() else {
        return finish(session, &recovered, Some(now), done, None);
    };
    if let Step::Unreplayable { what } = &next.step {
        return finish(session, &recovered, Some(now), done, Some(format!("{what} cannot be replayed")));
    }
    let expected = next.after;
    session.replay(next.step, move |reply| match reply {
        Ok(stamp) if stamp.model == expected.model && stamp.view == expected.view => {
            advance(session, recovered, now, plan, done + 1);
        }
        Ok(_) => finish(
            session,
            &recovered,
            Some(now),
            done + 1,
            Some("the workbook reached a different revision than it did the first time".into()),
        ),
        Err(reason) => finish(session, &recovered, Some(now), done, Some(refusal_text(reason))),
    });
}

/// Ends a restore. `now` is the workbook the steps went to, or `None` when it never opened.
fn finish(session: Session, recovered: &Recovered, now: Option<Stamp>, replayed: usize, stopped: Option<String>) {
    let state = session.local::<State>();
    if let Some(now) = now {
        if let Some(store) = session.journal_store() {
            // The restored session's journal is the steps as they were replayed, so that it
            // can be recovered in its turn. The set-aside copy has done its work.
            let (text, lines) = recovered.rewritten(now, replayed);
            let _ = store.set_text(Slot::Current, Some(&text));
            let _ = store.set_text(Slot::Recovered, None);
            session.adopt_journal(lines, recovered.drafts.clone());
        }
        session.restore_drafts(recovered.drafts.iter().map(|draft| (draft.at, draft.text.clone())).collect());
        if stopped.is_none()
            && let Some(selection) = recovered.selection.clone()
        {
            session.select(selection);
        }
        state.recovered.set(None);
    }
    let outcome = match stopped {
        None => Outcome::Exact { committed: recovered.committed(), drafts: recovered.drafts.len() },
        Some(why) => Outcome::Stopped { replayed, of: recovered.entries.len(), why },
    };
    state.outcome.set(Some(outcome.text()));
    state.busy.set(false);
}

/// Forgets the recovered work.
pub fn discard(session: Session) {
    let state = session.local::<State>();
    if state.busy.get_untracked() {
        return;
    }
    if let Some(store) = session.journal_store() {
        journal::discard(store.as_ref());
    }
    state.recovered.set(None);
    state.inspecting.set(false);
}

pub fn commands(session: Session) -> Vec<ViewCommand> {
    let state = session.local::<State>();
    vec![
        ViewCommand::global(RESTORE, "Restore recovered edits", &[], move |_| restore(session)),
        ViewCommand::global(INSPECT, "Inspect recovered edits", &[], move |_| {
            state.inspecting.update(|open| *open = !*open);
            Ok(())
        }),
        ViewCommand::global(DISCARD, "Discard recovered edits", &[], move |_| {
            discard(session);
            Ok(())
        }),
        ViewCommand::global(DISMISS, "Dismiss the recovery notice", &[], move |_| {
            state.outcome.set(None);
            Ok(())
        }),
    ]
}

/// What the page's test probe reports about recovery.
pub fn probe(session: Session) -> serde_json::Value {
    let state = session.local::<State>();
    serde_json::json!({
        "offer": state.recovered.with_untracked(|recovered| recovered.as_ref().map(Recovered::summary)),
        "lines": state.recovered.with_untracked(|recovered| recovered.as_ref().map(Recovered::lines)),
        "stopped": state.stopped.get_untracked(),
        "busy": state.busy.get_untracked(),
        "outcome": state.outcome.get_untracked(),
        "journal_off": session.journal_failure(),
    })
}

/// The recovery bar. It is not modal and covers no cell.
pub fn bar(session: Session) -> impl IntoView {
    let state = session.local::<State>();
    Effect::new(move |_| poll(session));
    let run = move |command: &'static str| move |_| {
        if let Err(reason) = session.command(command) {
            state.outcome.set(Some(format!("{reason:?}")));
        }
    };
    let offered = move || {
        offer(session).map(|summary| {
            let lines = move || {
                state.inspecting.get().then(|| {
                    let lines = state.recovered.with(|recovered| recovered.as_ref().map(Recovered::lines)).unwrap_or_default();
                    view! {
                        <ol class="dna-recovery-diff" data-dnacalc="recovery-diff">
                            {lines.into_iter().map(|line| view! { <li>{line}</li> }).collect_view()}
                        </ol>
                    }
                })
            };
            view! {
                <div class="dna-recovery" role="status" data-dnacalc="recovery-bar">
                    <span data-dnacalc="recovery-summary">{summary}</span>
                    <button type="button" data-command=RESTORE disabled=move || state.busy.get() on:click=run(RESTORE)>"Restore"</button>
                    <button type="button" data-command=INSPECT aria-expanded=move || if state.inspecting.get() { "true" } else { "false" }
                        on:click=run(INSPECT)>"Inspect diff"</button>
                    <button type="button" data-command=DISCARD disabled=move || state.busy.get() on:click=run(DISCARD)>"Discard"</button>
                    {lines}
                </div>
            }
        })
    };
    let outcome = move || {
        state.outcome.get().map(|text| view! {
            <div class="dna-recovery" role="status" data-dnacalc="recovery-outcome">
                <span data-dnacalc="recovery-outcome-text">{text}</span>
                <button type="button" data-command=DISMISS on:click=run(DISMISS)>"Dismiss"</button>
            </div>
        })
    };
    view! { {offered} {outcome} }
}

//! Durable recovery: the offer to restore what an earlier session left, and the replay.
//!
//! A session writes a crash-recovery journal ([`dna_skin_runtime::journal`]) to the store its
//! host gives it. When a session starts and finds the journal of one that ended abnormally, or
//! when its own workbook service stops, a bar that covers no cell offers Restore, Inspect diff
//! and Discard. Restore replays the committed steps once, in order, onto the workbook they were
//! made on, one open workbook after the other, and puts uncommitted text back as held drafts. It
//! never applies a draft.

use crate::{Seam, Session, ViewCommand, refusal_text};
use calc_skin::{Operation, Revision, Stamp, WorkbookId};
use dna_skin_runtime::journal::{self, Base, JournalStore, Outcome, Planned, Recovered, Recovery, Slot, Step};
use leptos::prelude::*;
use std::collections::VecDeque;
use std::rc::Rc;

pub const RESTORE: &str = "recovery.restore";
pub const INSPECT: &str = "recovery.inspect";
pub const DISCARD: &str = "recovery.discard";
pub const DISMISS: &str = "recovery.dismiss";

#[derive(Clone, Copy, Default)]
struct State {
    recovered: RwSignal<Option<Recovery>>,
    /// The workbook service of this session stopped: nothing more can be sent to it.
    stopped: RwSignal<bool>,
    inspecting: RwSignal<bool>,
    busy: RwSignal<bool>,
    /// What the last restore did, or why it could not start.
    outcome: RwSignal<Option<String>>,
    /// The file that the program opened in this page's window, until the workbook is there.
    opened: StoredValue<Option<(String, Vec<u8>)>>,
    /// A restore brought some workbooks back while others did not open: this session's journal goes on from it.
    restored: StoredValue<bool>,
    /// This start was asked for by Restore: the replay begins without another click.
    auto: RwSignal<bool>,
}

/// Gives the session its journal store and offers what the session before it left.
pub fn attach(session: Session, store: Rc<dyn JournalStore>) {
    let state = session.local::<State>();
    let asked = store.take_restart();
    let recovered = session.attach_journal(store);
    if recovered.is_none()
        && let Some(store) = session.journal_store()
    {
        store.settled();
    }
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

/// The program opened this file in the window of this page: what the session commits is recovered onto it.
pub fn opened(session: Session, name: String, bytes: Vec<u8>) {
    session.local::<State>().opened.set_value(Some((name, bytes)));
    poll(session);
}

/// The program kept a copy of the workbook, as it was at `at`, with what macros or add-ins changed in it.
pub fn kept(session: Session, name: &str, bytes: &[u8], at: Stamp) {
    session.journal_kept(name, bytes, at);
}

/// Starts the replay a restart was made for, once the workbook is there.
pub fn poll(session: Session) {
    let state = session.local::<State>();
    if let Some(at) = session.stamp()
        && let Some((name, bytes)) = state.opened.try_update_value(Option::take).flatten()
    {
        session.journal_opened(&name, &bytes, at);
    }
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
        && stamp.is_some_and(|stamp| stamp.model == Revision(0) || !recovered.books.iter().any(|book| book.base == Base::Blank));
    let Some(stamp) = stamp.filter(|_| untouched) else {
        // What an earlier restore brought back in this session comes back with the rest, and with what was done to it since.
        if state.restored.get_value()
            && let Some(restored) = store.text(Slot::Current)
        {
            let _ = store.set_text(Slot::Recovered, Some(&together(restored, &recovered)));
        }
        let _ = store.set_text(Slot::Current, None);
        if store.restart() {
            return Ok(());
        }
        return Err("This session already has changes. Reload the page, then choose Restore.".into());
    };
    state.busy.set(true);
    state.inspecting.set(false);
    state.outcome.set(None);
    // A workbook's commands are older than those of the workbook before it, and the workbook service takes no command
    // that is older than the last. So with several, each command gets a new number.
    let renumber = (recovered.books.len() > 1).then(|| recovered.last_command());
    let last = recovered.books.last().map(|book| book.opened.workbook);
    let mut waiting: VecDeque<_> = recovered.books.into();
    // The changes of the blank workbook go to the one that is here, before a file opens.
    if let Some(blank) = waiting.iter().position(|book| book.base == Base::Blank).and_then(|place| waiting.remove(place)) {
        waiting.push_front(blank);
    }
    Restore { session, store, blank: stamp, waiting, last, renumber, done: Vec::new() }.next();
    Ok(())
}

/// The journal of what was restored, followed by what was not. Two sessions can have given their workbooks the same
/// identity, so one that is taken gets another.
fn together(restored: String, waiting: &Recovery) -> String {
    let mut taken: Vec<_> = Recovery::read(&restored).iter().flat_map(|held| &held.books).map(|book| book.opened.workbook).collect();
    let mut text = restored;
    for book in &waiting.books {
        let mut opened = book.opened;
        if taken.contains(&opened.workbook) {
            let all = taken.iter().chain(waiting.books.iter().map(|book| &book.opened.workbook));
            opened.workbook = WorkbookId(all.map(|id| id.0).max().unwrap_or(0) + 1);
            text.push_str(&book.rewritten(opened, book.entries.len()));
        } else {
            text.push_str(&book.unchanged());
        }
        taken.push(opened.workbook);
    }
    text
}

/// A restore under way, one workbook after the other.
struct Restore {
    session: Session,
    store: Rc<dyn JournalStore>,
    /// The workbook that the session began with.
    blank: Stamp,
    waiting: VecDeque<Recovered>,
    /// The workbook, by its lost identity, that was worked on last.
    last: Option<WorkbookId>,
    /// The number of the last command, where each gets a new one.
    renumber: Option<u64>,
    done: Vec<Restored>,
}

struct Restored {
    book: Recovered,
    /// The workbook the steps went to, or `None` when it never opened.
    now: Option<Stamp>,
    replayed: usize,
    /// Why not every step was replayed.
    stopped: Option<String>,
}

impl Restore {
    fn next(mut self) {
        let Some(book) = self.waiting.pop_front() else { return self.finish() };
        match book.base.clone() {
            Base::Blank => {
                let now = self.blank;
                self.play(book, now);
            }
            Base::File { name, key, .. } => {
                let (session, store) = (self.session, self.store.clone());
                let shown = session.stamp().unwrap_or(self.blank).workbook;
                store.base(&key, Box::new(move |bytes| match bytes {
                    Some(bytes) => session.reopen(name.clone(), bytes, move |opened| match opened {
                        // The answer names the workbook on show. Where that is still the one from before, the file went to
                        // another window, and its steps don't belong here.
                        Ok(stamp) if stamp.workbook == shown => {
                            let why = format!("another workbook with the name {name} is open. Close it, then choose Restore again");
                            self.end(book, None, 0, Some(why));
                        }
                        Ok(stamp) => self.play(book, stamp),
                        Err(reason) => self.end(book, None, 0, Some(refusal_text(reason))),
                    }),
                    None => self.end(book, None, 0, Some("the opened workbook was not kept with the journal".into())),
                }));
            }
        }
    }

    fn play(self, book: Recovered, now: Stamp) {
        let plan: VecDeque<Planned> = book.plan(now).into();
        self.advance(book, now, plan, 0);
    }

    fn advance(mut self, book: Recovered, now: Stamp, mut plan: VecDeque<Planned>, done: usize) {
        let Some(next) = plan.pop_front() else {
            return self.end(book, Some(now), done, None);
        };
        if let Step::Unreplayable { what } = &next.step {
            return self.end(book, Some(now), done, Some(format!("{what} cannot be replayed")));
        }
        let Planned { mut step, after: expected } = next;
        if let (Step::Commit(batch), Some(last)) = (&mut step, &mut self.renumber) {
            *last += 1;
            batch.id = last.to_string();
        }
        let session = self.session;
        session.replay(step, move |reply| match reply {
            Ok(stamp) if stamp.model == expected.model && stamp.view == expected.view => {
                self.advance(book, now, plan, done + 1);
            }
            Ok(_) => {
                let why = "the workbook reached a different revision than it did the first time";
                self.end(book, Some(now), done + 1, Some(why.into()));
            }
            Err(reason) => self.end(book, Some(now), done, Some(refusal_text(reason))),
        });
    }

    fn end(mut self, book: Recovered, now: Option<Stamp>, replayed: usize, stopped: Option<String>) {
        if let Some(now) = now {
            self.session.restore_drafts(now, book.drafts.clone());
        }
        self.done.push(Restored { book, now, replayed, stopped });
        self.next();
    }

    fn finish(self) {
        let Self { session, store, last, done, .. } = self;
        let state = session.local::<State>();
        let several = done.len() > 1;
        let outcome = match done.iter().find_map(|one| Some((one, one.stopped.clone()?))) {
            None => Outcome::Exact {
                copies: done.iter().filter(|one| one.book.changed).count(),
                committed: done.iter().map(|one| one.book.committed()).sum(),
                drafts: done.iter().map(|one| one.book.drafts.len()).sum(),
            },
            Some((one, why)) => Outcome::Stopped {
                replayed: done.iter().map(|one| one.replayed).sum(),
                of: done.iter().map(|one| one.book.entries.len()).sum(),
                why: if several { format!("{}: {why}", one.book.name()) } else { why },
            },
        };
        if let Some(front) = done.iter().find(|one| Some(one.book.opened.workbook) == last)
            && let Some(now) = front.now
        {
            // The blank workbook went first, and the files that opened after it are on show.
            if several && front.book.base == Base::Blank {
                session.operate(Operation::SwitchWorkbook { to: now.workbook }, None);
            } else if front.stopped.is_none()
                && let Some(selection) = front.book.selection.clone()
            {
                select_in_view(session, selection);
            }
        }
        let (restored, lost): (Vec<_>, Vec<_>) = done.into_iter().partition(|one| one.now.is_some());
        if !restored.is_empty() {
            if restored.iter().any(|one| one.book.changed) {
                store.restored();
            }
            // The restored session's journal is the steps as they were replayed, so that it can be recovered in its
            // turn. The set-aside copy has done its work, but for a workbook that did not open.
            let text: String =
                restored.iter().filter_map(|one| Some(one.book.rewritten(one.now?, one.replayed))).collect();
            let _ = store.set_text(Slot::Current, Some(&text));
            state.restored.set_value(!lost.is_empty());
            session.adopt_journal();
            let kept: String = lost.iter().map(|one| one.book.unchanged()).collect();
            let _ = store.set_text(Slot::Recovered, (!lost.is_empty()).then_some(&kept));
            let books: Vec<_> = lost.into_iter().map(|one| one.book).collect();
            state.recovered.set((!books.is_empty()).then_some(Recovery { books }));
        }
        state.outcome.set(Some(outcome.text()));
        state.busy.set(false);
    }
}

/// Goes back to what was selected. Work in a Notebook can leave the selection on its hidden sheet, where the next entry
/// would replace a formula that nobody sees: then it is the first sheet that has a tab.
fn select_in_view(session: Session, selection: calc_skin::Selection) {
    session.ask_once(calc_skin::query::Summary, move |answer| {
        let hidden = |at: &calc_skin::grid::Key| answer.as_ref().is_ok_and(|answer| {
            answer.body.sheets.iter().any(|own| !own.visible && own.sheet == calc_skin::grid::Sheet(at.0, at.1))
        });
        let first = answer.as_ref().ok().and_then(|answer| answer.body.sheets.iter().find(|own| own.visible)).map(|own| own.sheet);
        match (selection.active.as_ref().is_some_and(hidden), first) {
            (true, Some(sheet)) => session.select_cell(calc_skin::grid::Key(sheet.0, sheet.1, 1, 1)),
            _ => session.select(selection),
        }
    });
}

/// Forgets the recovered work.
pub fn discard(session: Session) {
    let state = session.local::<State>();
    if state.busy.get_untracked() {
        return;
    }
    if let Some(store) = session.journal_store() {
        journal::discard(store.as_ref());
        store.settled();
    }
    state.recovered.set(None);
    state.restored.set_value(false);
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
        "offer": state.recovered.with_untracked(|recovered| recovered.as_ref().map(Recovery::summary)),
        "lines": state.recovered.with_untracked(|recovered| recovered.as_ref().map(Recovery::lines)),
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
    // What closed, by whoever closed it, is not to be recovered.
    let open = crate::windows::followed(session);
    Effect::new(move |_| if let crate::Live::Ready(open) = session.read(open) {
        session.journal_open_workbooks(&open.body);
    });
    let run = move |command: &'static str| move |_| {
        if let Err(reason) = session.command(command) {
            state.outcome.set(Some(format!("{reason:?}")));
        }
    };
    let offered = move || {
        offer(session).map(|summary| {
            let lines = move || {
                state.inspecting.get().then(|| {
                    let lines = state.recovered.with(|recovered| recovered.as_ref().map(Recovery::lines)).unwrap_or_default();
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

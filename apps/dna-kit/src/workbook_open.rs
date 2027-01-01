//! Opening a workbook and closing the one on show, and the operator's review before an edited one goes.
//!
//! A window that shows one of several open workbooks opens the next beside them, and nothing is lost. Where the host
//! holds one workbook, the next takes its place.
use crate::{Live, Seam, Session, ViewCommand, unsent};
use calc_skin::{Budget, CloseSummary, Coverage, Operation, Refusal, WorkbookId, query};
use leptos::prelude::*;

const KEEP: &str = "file.keep-open";
const REPLACE: &str = "file.replace-workbook";

/// What takes the place of the workbook on show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Next {
    /// The file the person chose.
    #[default]
    File,
    /// The empty workbook New makes.
    New,
    /// The empty workbook that stands in a page whose workbook was closed.
    Closed,
}

impl Next {
    fn discard(self) -> &'static str {
        match self {
            Self::File => "Discard changes and open",
            Self::New => "Discard changes and start a new workbook",
            Self::Closed => "Discard changes and close",
        }
    }
}

/// What happens once the workbook on show may go.
enum Then {
    Open { name: String, bytes: Vec<u8> },
    /// It closes, and another open one comes on show. The file here is the same one, read again.
    Close(WorkbookId, Option<(String, Vec<u8>)>),
}

impl Then {
    fn go(self, session: Session) {
        match self {
            Self::Open { name, bytes } => session.open(name, bytes),
            Self::Close(workbook, again) => {
                session.operate(Operation::CloseWorkbook { workbook }, None);
                if let Some((name, bytes)) = again {
                    session.open(name, bytes);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Review {
    current: RwSignal<Option<WorkbookId>>,
    incoming: StoredValue<Option<Then>, LocalStorage>,
    next: RwSignal<Next>,
    element: NodeRef<leptos::html::Dialog>,
}

impl Review {
    fn clear(self) -> Option<Then> {
        self.current.set(None);
        self.incoming.try_update_value(Option::take).flatten()
    }

    fn matches(self, session: Session) -> bool {
        self.current.get()
            .is_some_and(|book| session.stamp().is_some_and(|stamp| stamp.workbook == book))
    }
}

/// Opens the workbook, beside the others or, once the person agreed to lose what they changed, in place of the one on show.
pub fn request(session: Session, name: String, bytes: Vec<u8>) {
    replace(session, Next::File, name, bytes);
}

/// [`request`] for a workbook that no file holds yet.
pub fn replace(session: Session, next: Next, name: String, bytes: Vec<u8>) {
    let again = || session.summary().is_some_and(|book| book.name.eq_ignore_ascii_case(&name));
    match shown(session) {
        Some(workbook) if !session.opens_beside() => review(session, next, workbook, Then::Open { name, bytes }),
        // No two open workbooks have one name.
        Some(workbook) if untrack(again) => review(session, next, workbook, Then::Close(workbook, Some((name, bytes)))),
        _ => session.open(name, bytes),
    }
}

/// Closes the workbook on show, once the person agreed to lose what they changed in it.
pub fn close(session: Session) {
    match shown(session) {
        Some(workbook) => review(session, Next::Closed, workbook, Then::Close(workbook, None)),
        None => session.refuse(Refusal::Invalid { reason: "Finish or cancel the cell edit first.".into() }),
    }
}

/// The workbook on show, while nothing is being typed or applied.
fn shown(session: Session) -> Option<WorkbookId> {
    let idle = session.edit().is_none() && matches!(session.seam(), Seam::Idle);
    session.stamp().filter(|_| idle).map(|stamp| stamp.workbook)
}

fn review(session: Session, next: Next, workbook: WorkbookId, then: Then) {
    let review = session.local::<Review>();
    review.incoming.set_value(Some(then));
    review.next.set(next);
    review.current.set(Some(workbook));
}

pub fn commands(session: Session) -> Vec<ViewCommand> {
    let review = session.local::<Review>();
    vec![
        ViewCommand::global(KEEP, "Keep the current workbook open", &[], move |_| {
            review.clear();
            Ok(())
        }),
        ViewCommand::global(REPLACE, "Discard changes and open the selected workbook", &[], move |_| {
            if !untrack(|| review.matches(session)) {
                return Err("The reviewed workbook changed".into());
            }
            review.clear().ok_or("Choose a workbook to open")?.go(session);
            Ok(())
        }).when("!editing"),
    ]
}

pub fn mount(session: Session) -> impl IntoView {
    let review = session.local::<Review>();
    let active = Memo::new(move |_| review.matches(session));
    let facts = session.following_with_budget::<query::CloseSummaryOf>(Budget {
        cells: 65_536,
        nodes: 65_536,
        edges: 0,
        bytes: 4096,
        millis: 1000,
    });
    let reading = Memo::new(move |_| facts.at(active.get().then_some(query::CloseSummaryOf)));
    let waiting = Memo::new(move |_| unsent::sentence(&unsent::waiting(session)));
    let summary = Memo::new(move |_| match reading.get() {
        Live::Ready(answer) if answer.coverage == Coverage::Complete => {
            let changes = answer.body.has_changes.then(|| close_text(answer.body));
            match (changes, waiting.get()) {
                (Some(changes), Some(typed)) => Some(format!("{changes}. {typed}")),
                (changes, typed) => changes.or(typed),
            }
        }
        Live::Refused(_) | Live::Ready(_) => Some("This workbook may have changes".into()),
        _ => None,
    });
    Effect::new(move |_| {
        if review.current.get().is_some() && !active.get() {
            review.clear();
        }
        if active.get()
            && matches!(reading.get(), Live::Ready(answer)
                if answer.coverage == Coverage::Complete && !answer.body.has_changes)
            && waiting.with(Option::is_none)
            && let Some(then) = review.clear()
        {
            then.go(session);
        }
    });
    crate::dialog::show_modal(review.element);
    view! {
        <Show when=move || summary.get().is_some()>
            <dialog class="dna-workbook-dialog" data-dnacalc="close-workbook" node_ref=review.element
                data-dna-action-field aria-labelledby="dna-close-title"
                on:cancel=move |event: leptos::ev::Event| {
                    event.prevent_default();
                    let _ = session.command(KEEP);
                }>
                <h2 id="dna-close-title">{move || session.summary().map(|book| format!("Close {}?", book.name))}</h2>
                <p aria-live="polite">{move || summary.get()}</p>
                <div class="dna-page-tools">
                    <button type="button" data-command=KEEP autofocus=true
                        on:click=move |_| { let _ = session.command(KEEP); }>"Keep open"</button>
                    <button type="button" data-command=REPLACE
                        on:click=move |_| { let _ = session.command(REPLACE); }>{move || review.next.get().discard()}</button>
                </div>
            </dialog>
        </Show>
    }
}

fn close_text(changes: CloseSummary) -> String {
    let mut actions = Vec::new();
    if changes.added_scenarios > 0 {
        let noun = if changes.added_scenarios == 1 { "scenario" } else { "scenarios" };
        actions.push(format!("added {} {noun}", changes.added_scenarios));
    }
    if changes.changed_inputs > 0 {
        let noun = if changes.changed_inputs == 1 { "input" } else { "inputs" };
        actions.push(format!("changed {} {noun}", changes.changed_inputs));
    }
    if changes.layout_edited {
        actions.push("changed the workbook layout".into());
    }
    if actions.is_empty() {
        "This workbook has changes".into()
    } else {
        format!("You {}", actions.join(" and "))
    }
}

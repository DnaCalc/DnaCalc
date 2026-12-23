//! The Comments pane of the Review tab: the comments of the active worksheet, and the way to those of the other ones.
//! Microsoft describes it in "Insert comments and notes in Excel" (support.microsoft.com), under "Comments Task Pane".

use calc_skin::{CellReview, SheetComment, address, grid::{Key, Sheet}, query};
use dna_kit::{
    Invocation, Live, Session, ViewCommand,
    commands::{CommandId, StateBinding},
    note_display::NoteDisplay,
    view::{DockSide, DockSpec},
};
use leptos::prelude::*;

const OPEN: &str = "grid.show-comments";

fn visible(session: Session) -> bool {
    session.local::<NoteDisplay>().comments_beside(&session.view())
}

fn focus_grid(session: Session) {
    if let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() {
        let _ = grid.focus();
    }
}

fn toggle(session: Session) {
    let shown = !untrack(|| visible(session));
    session.local::<NoteDisplay>().comments.set(shown.then(|| session.view()));
    if !shown {
        focus_grid(session);
    }
}

pub(super) fn command(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> ViewCommand {
    ViewCommand::new(view, OPEN, "Show Comments", &[], move |_| {
        toggle(session);
        Ok(())
    })
    .when("!editing")
    .state(StateBinding::CommentsPane)
}

pub(super) fn spec() -> DockSpec {
    DockSpec {
        id: "comments".into(),
        command: OPEN.into(),
        label: "Comments".into(),
        mount: std::rc::Rc::new(mount),
        movable: false,
        panel: None,
    }
}

fn mount(session: Session, side: DockSide) -> AnyView {
    if side != DockSide::Right {
        return ().into_any();
    }
    view! { <Show when=move || visible(session)>{move || pane(session)}</Show> }.into_any()
}

fn pane(session: Session) -> AnyView {
    let sheet = Memo::new(move |_| session.active().map(|at| Sheet(at.0, at.1)));
    let comments = session.following::<query::CommentsOf>();
    let everywhere = session.following::<query::AllReviewedCells>();
    let onward = move || {
        let Live::Ready(answer) = everywhere.at(Some(query::AllReviewedCells {})) else { return None };
        let tabs: Vec<Sheet> = session.summary()?.sheets.into_iter().map(|tab| tab.sheet).collect();
        let commented = answer.body.cells.iter().filter(|cell| cell.threaded).map(|cell| cell.at).collect::<Vec<_>>();
        next_sheet(&tabs, &commented, sheet.get()?)
    };
    view! {
        <aside class="dna-selection-pane" aria-label="Comments" data-dnacalc="comments-pane">
            <header>
                <h2>"Comments"</h2>
                <button type="button" aria-label="Close Comments" data-dnacalc="comments-pane-close"
                    on:click=move |_| toggle(session)>"×"</button>
            </header>
            {move || {
                let sheet = sheet.get()?;
                Some(match comments.at(Some(query::CommentsOf { sheet })) {
                    Live::Ready(answer) if answer.body.comments.is_empty() =>
                        view! { <p>"There are no comments on this sheet."</p> }.into_any(),
                    Live::Ready(answer) => view! {
                        <ul>{answer.body.comments.into_iter().map(|comment| conversation(session, comment)).collect_view()}</ul>
                    }.into_any(),
                    Live::Refused(reason) =>
                        view! { <p role="alert">{dna_kit::refusal_text(reason)}</p> }.into_any(),
                    _ => view! { <p>"Loading comments…"</p> }.into_any(),
                })
            }}
            {move || onward().map(|(at, first)| view! {
                <button type="button" class="dna-comments-onward" data-dnacalc="comments-onward"
                    on:click=move |_| session.navigate_cell(at)>
                    {if first { "Return to first comment" } else { "See more comments" }}
                </button>
            })}
        </aside>
    }
    .into_any()
}

fn conversation(session: Session, comment: SheetComment) -> AnyView {
    let SheetComment { at, review: CellReview { messages, .. } } = comment;
    let cell = address::address(at.2, at.3);
    let body = if messages.is_empty() {
        view! { <span>"This conversation is too long to show here."</span> }.into_any()
    } else {
        messages.into_iter().map(|message| view! {
            <span class="dna-comment-message"><b>{message.author}</b>{message.text}</span>
        }).collect_view().into_any()
    };
    let reply = move |_| {
        session.navigate_cell(at);
        let _ = session.run(&Invocation { command: CommandId::new("classic.cell-comment"), args: serde_json::Value::Null });
    };
    view! {
        <li data-comment=cell.clone()>
            <button type="button" aria-pressed=move || (session.active() == Some(at)).to_string()
                on:click=move |_| session.navigate_cell(at)>
                <span class="dna-comment-cell">{cell.clone()}</span>
                {body}
            </button>
            <button type="button" class="dna-comment-reply" aria-label=format!("Reply to the comment in {cell}")
                on:click=reply>"Reply"</button>
        </li>
    }
    .into_any()
}

/// The first comment of the next worksheet that has any, in tab order. After the last one it is the workbook's first
/// comment again, and the answer says so.
fn next_sheet(tabs: &[Sheet], commented: &[Key], here: Sheet) -> Option<(Key, bool)> {
    let place = |sheet: Sheet| tabs.iter().position(|&tab| tab == sheet);
    let here = place(here)?;
    let of = |at: &Key| place(Sheet(at.0, at.1));
    let first = |keep: &dyn Fn(usize) -> bool| commented.iter()
        .filter_map(|at| Some((of(at)?, at.2, at.3, *at)))
        .filter(|(tab, ..)| keep(*tab))
        .min_by_key(|(tab, row, column, _)| (*tab, *row, *column))
        .map(|(.., at)| at);
    first(&|tab| tab > here).map(|at| (at, false))
        .or_else(|| first(&|tab| tab < here).map(|at| (at, true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__more_comments_lead_through_the_sheets_and_back_to_the_first() {
        let tabs = [Sheet(0, 3), Sheet(0, 1), Sheet(0, 2)];
        let cell = |sheet, row, column| Key(0, sheet, row, column);
        let commented = [cell(1, 4, 1), cell(1, 2, 5), cell(3, 9, 9)];
        assert_eq!(next_sheet(&tabs, &commented, Sheet(0, 3)), Some((cell(1, 2, 5), false)));
        assert_eq!(next_sheet(&tabs, &commented, Sheet(0, 1)), Some((cell(3, 9, 9), true)));
        assert_eq!(next_sheet(&tabs, &commented, Sheet(0, 2)), Some((cell(3, 9, 9), true)));
        assert_eq!(next_sheet(&tabs, &[cell(1, 4, 1)], Sheet(0, 1)), None);
    }
}

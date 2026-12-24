//! The Comments pane of the Review tab: the comments of the active worksheet, and the way to those of the other ones.
//! Microsoft describes it in "Insert comments and notes in Excel" (support.microsoft.com), under "Comments Task Pane".

use calc_skin::{SheetComment, address, grid::{Key, Sheet}, query};
use dna_kit::{
    Invocation, Live, Session, ViewCommand,
    commands::{CommandId, StateBinding},
    note_display::NoteDisplay,
    pane_form::{self, Control, Event, Kind, PRESS, Pane, Place, Room, mark},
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
    let onward = Memo::new(move |_| {
        let Live::Ready(answer) = everywhere.at(Some(query::AllReviewedCells {})) else { return None };
        let tabs: Vec<Sheet> = session.summary()?.sheets.into_iter().map(|tab| tab.sheet).collect();
        let commented = answer.body.cells.iter().filter(|cell| cell.threaded).map(|cell| cell.at).collect::<Vec<_>>();
        next_sheet(&tabs, &commented, sheet.get()?)
    });
    let listed = Memo::new(move |_| {
        let Some(sheet) = sheet.get() else { return Err(String::new()) };
        match comments.at(Some(query::CommentsOf { sheet })) {
            Live::Ready(answer) if answer.body.comments.is_empty() => Err("There are no comments on this sheet.".to_owned()),
            Live::Ready(answer) => Ok(answer.body.comments),
            Live::Refused(reason) => Err(dna_kit::refusal_text(reason)),
            _ => Err("Loading comments…".to_owned()),
        }
    });
    let body = move |room: Room| {
        let mut controls = Vec::new();
        let mut top = room.top;
        listed.with(|listed| match listed {
            Err(text) => controls.push(pane_form::words("words", text.clone(), room, top)),
            Ok(comments) => {
                let active = session.active();
                for (at, comment) in comments.iter().enumerate() {
                    conversation(&mut controls, room, at, comment, active == Some(comment.at));
                }
            }
        });
        if let Some(last) = controls.last() {
            top = last.place.y + last.place.h + 10.;
        }
        if let Some((_, first)) = onward.get() {
            controls.push(Control {
                caption: if first { "Return to first comment" } else { "See more comments" }.to_owned(),
                marks: vec![mark("data-dnacalc", "comments-onward")],
                ..Control::new(ONWARD, Kind::Button { default: false }, Place { x: room.left, y: top, w: 116., h: 18. })
            });
        }
        controls
    };
    let on_event = move |event: Event| {
        let Event::Pressed { id } = event else { return };
        if id == ONWARD {
            onward.get_untracked().map(|(at, _)| session.navigate_cell(at));
            return;
        }
        let Some((what, at)) = id.split_once(' ') else { return };
        let at = at.parse::<usize>().ok().and_then(|at| listed.with_untracked(|listed| listed.as_ref().ok()?.get(at).map(|comment| comment.at)));
        let Some(at) = at else { return };
        session.navigate_cell(at);
        if what == REPLY {
            let _ = session.run(&Invocation { command: CommandId::new("classic.cell-comment"), args: serde_json::Value::Null });
        }
    };
    let close = Callback::new(move |()| toggle(session));
    pane_form::pane(session, Pane { component: "comments-pane", title: "Comments", close, dropped: None }, body, on_event, |_, _| false)
}

const ONWARD: &str = "onward";
const REPLY: &str = "reply";

/// A comment with its replies, below what stands there: the cell, each message under its author, and Reply. A click
/// on any of it goes to the cell.
fn conversation(controls: &mut Vec<Control>, room: Room, at: usize, comment: &SheetComment, active: bool) {
    let cell = address::address(comment.at.2, comment.at.3);
    let mut top = controls.last().map_or(room.top, |last| last.place.y + last.place.h + 8.);
    let marks = |part: &str| vec![mark("data-comment", &cell), mark("data-part", part), mark(PRESS, format!("go {at}"))];
    let mut add = |id: String, text: &str, bold: bool, part: &str| {
        let words = pane_form::words(&id, text, room, top);
        top += words.place.h + 1.;
        controls.push(Control { bold, marks: marks(part), ..words });
    };
    add(format!("cell {at}"), &cell, active, "cell");
    let messages = &comment.review.messages;
    if messages.is_empty() {
        add(format!("long {at}"), "This conversation is too long to show here.", false, "message");
    }
    for (number, message) in messages.iter().enumerate() {
        add(format!("author {at} {number}"), &message.author, true, "author");
        add(format!("text {at} {number}"), &message.text, false, "message");
    }
    controls.push(Control {
        caption: "Reply".to_owned(),
        marks: vec![mark("data-comment-reply", &cell), mark("aria-label", format!("Reply to the comment in {cell}"))],
        ..Control::new(format!("{REPLY} {at}"), Kind::Button { default: false }, Place { x: room.left, y: top + 2., w: 40., h: 17. })
    });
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

//! Watch Window: the cells that the workbook watches, on any worksheet, with what they hold now. Microsoft describes it
//! in "Watch a formula and its result by using the Watch Window" (support.microsoft.com). The workbook keeps the cells.

use calc_skin::{ModelChange, WatchedCell, address, grid::{Key, Sheet}, query};
use dna_kit::{
    Invocation, Live, Session, ViewCommand,
    commands::{CommandId, StateBinding},
    note_display::WatchDisplay,
    pane_form::{self, Choose, Control, Event, KeyInput, Kind, Pane, Place, Room, Value, mark},
    view::{DockSide, DockSpec},
};
use leptos::prelude::*;

const OPEN: &str = "grid.watch-window";

fn visible(session: Session) -> bool {
    session.local::<WatchDisplay>().beside(&session.view())
}

fn toggle(session: Session) {
    let shown = !untrack(|| visible(session));
    session.local::<WatchDisplay>().owner.set(shown.then(|| session.view()));
    if !shown && let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() {
        let _ = grid.focus();
    }
}

pub(super) fn command(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> ViewCommand {
    ViewCommand::new(view, OPEN, "Watch Window", &[], move |_| {
        toggle(session);
        Ok(())
    })
    .when("!editing")
    .state(StateBinding::WatchWindow)
}

pub(super) fn spec() -> DockSpec {
    DockSpec {
        id: "watch-window".into(),
        command: OPEN.into(),
        label: "Watch Window".into(),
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

/// Takes the chosen cells off the list.
fn remove(session: Session, chosen: RwSignal<Vec<Key>>) {
    let cells = chosen.get_untracked();
    if cells.is_empty() {
        return;
    }
    if let Some(stamp) = session.stamp() {
        chosen.set(Vec::new());
        session.submit(super::model_batch(stamp, "Delete Watch", ModelChange::Watch { add: Vec::new(), remove: cells }));
    }
}

const COLUMNS: [&str; 6] = ["Book", "Sheet", "Name", "Cell", "Value", "Formula"];
/// The width of each column but the last, in points: the last one takes what is left.
const WIDTHS: [f64; 5] = [54., 46., 40., 34., 46.];

fn pane(session: Session) -> AnyView {
    let watched = session.following::<query::WatchedCellsOf>();
    let chosen = RwSignal::new(Vec::<Key>::new());
    let cells = Memo::new(move |_| match watched.at(Some(query::WatchedCellsOf {})) {
        Live::Ready(answer) if answer.body.cells.is_empty() => Err("No cell is watched.".to_owned()),
        Live::Ready(answer) => Ok(answer.body.cells),
        Live::Refused(reason) => Err(dna_kit::refusal_text(reason)),
        _ => Err("Reading the watched cells…".to_owned()),
    });
    let at = move |row: usize| cells.with_untracked(|cells| cells.as_ref().ok()?.get(row).map(|cell| cell.at));
    let body = move |room: Room| {
        let button = |id: &str, caption: &str, x: f64, w: f64| Control {
            caption: caption.to_owned(),
            marks: vec![mark("data-dnacalc", format!("watch-{id}"))],
            ..Control::new(id, Kind::Button { default: false }, Place { x, y: room.top, w, h: 18. })
        };
        let delete = Control { enabled: chosen.with(|chosen| !chosen.is_empty()), ..button("delete", "Delete Watch", room.left + 70., 66.) };
        let mut controls = vec![button("add", "Add Watch…", room.left, 64.), delete];
        let top = room.top + 24.;
        cells.with(|cells| match cells {
            Err(text) => controls.push(pane_form::words("words", text.clone(), room, top)),
            Ok(cells) => {
                let mut x = room.left + 6.;
                for (at, name) in COLUMNS.into_iter().enumerate() {
                    let w = WIDTHS.get(at).copied().unwrap_or(room.left + room.width - x);
                    controls.push(Control {
                        caption: name.to_owned(),
                        bold: true,
                        ..Control::new(format!("column-{at}"), Kind::Label { wrap: false }, Place { x, y: top, w, h: 12. })
                    });
                    x += w;
                }
                controls.push(list(session, cells, &chosen.get(), Place {
                    x: room.left, y: top + 14., w: room.width, h: (room.top + room.height - top - 14.).max(40.),
                }));
            }
        });
        controls
    };
    let on_event = move |event: Event| match event {
        Event::Pressed { id } if id == "add" => {
            let _ = session.run(&Invocation { command: CommandId::new("classic.add-watch"), args: serde_json::Value::Null });
        }
        Event::Pressed { id } if id == "delete" => remove(session, chosen),
        Event::Changed { value: Value::Rows(rows), .. } => chosen.set(rows.into_iter().filter_map(at).collect()),
        Event::Opened { row, .. } => drop(at(row).map(|at| session.navigate_cell(at))),
        _ => {}
    };
    let on_key = move |input: &KeyInput, id: Option<&str>| {
        if id != Some(LIST) || input.ctrl || input.alt || input.shift {
            return false;
        }
        match input.key.as_str() {
            "Enter" => chosen.with_untracked(|chosen| chosen.last().copied()).map(|at| session.navigate_cell(at)).is_some(),
            "Delete" => {
                remove(session, chosen);
                true
            }
            _ => false,
        }
    };
    let close = Callback::new(move |()| toggle(session));
    pane_form::pane(session, Pane { component: "watch-window", title: "Watch Window", close, dropped: None }, body, on_event, on_key)
}

const LIST: &str = "cells";

fn list(session: Session, cells: &[WatchedCell], chosen: &[Key], place: Place) -> Control {
    let summary = session.summary();
    let book = summary.as_ref().map(|summary| summary.name.clone()).unwrap_or_default();
    let tab = |at: Key| {
        summary.as_ref()
            .and_then(|summary| summary.sheets.iter().find(|tab| tab.sheet == Sheet(at.0, at.1)))
            .map(|tab| tab.name.clone())
            .unwrap_or_default()
    };
    let row = |cell: &WatchedCell| {
        vec![book.clone(), tab(cell.at), cell.name.clone().unwrap_or_default(), address::address(cell.at.2, cell.at.3), cell.value.clone(), cell.formula.clone().unwrap_or_default()]
    };
    let mut columns = WIDTHS.to_vec();
    columns.push((place.w - WIDTHS.iter().sum::<f64>() - 4.).max(60.));
    Control {
        items: cells.iter().map(row).collect(),
        names: cells.iter().map(|cell| address::address(cell.at.2, cell.at.3)).collect(),
        row_marks: cells.iter().map(|cell| vec![mark("data-watch", address::address(cell.at.2, cell.at.3))]).collect(),
        value: Value::Rows(cells.iter().enumerate().filter(|(_, cell)| chosen.contains(&cell.at)).map(|(at, _)| at).collect()),
        ..Control::new(LIST, Kind::List { columns, choose: Choose::Extended, marks: false }, place)
    }
}

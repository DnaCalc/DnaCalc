//! The Row panel: the row of a table that the selection is in, as a form beside the worksheet. What a field is
//! comes from its cell: a list of allowed values, a checkbox, a formula, the number format and the fill. The panel
//! has no settings of its own.

use crate::model::{Kind, Source};
use crate::sources::{self, BUDGET};
use crate::state::State;
use calc_skin::grid::{Area, Key};
use calc_skin::{Batch, Change, Interest, ModelChange, TableEdit, TableShift, WorkbookCell, query};
use dna_kit::{DockSide, DockSpec, Live, Session, ToolSpec, ViewCommand, dock};
use leptos::prelude::*;

const OPEN: &str = "table.row-panel";

const PANEL: &str = "table-row";

/// Whether the window shows the panel.
pub(super) fn shown(session: Session) -> bool {
    dock::placed(session, PANEL).is_some()
}

pub(super) fn toggle(session: Session) {
    dock::toggle(session, PANEL);
}

/// Shows the panel for the card that has the keyboard.
pub(super) fn open(session: Session) {
    if !shown(session) {
        toggle(session);
    }
}

pub(super) fn tool() -> ToolSpec {
    ToolSpec {
        dock: DockSpec {
            id: PANEL.into(),
            command: OPEN.into(),
            label: "Row panel".into(),
            mount: std::rc::Rc::new(mount),
            movable: true,
            panel: None,
        },
        commands: |session| vec![ViewCommand::global(OPEN, "Row panel", &["Alt+Shift+R"], move |_| {
            toggle(session);
            Ok(())
        })],
    }
}

fn mount(session: Session, side: DockSide) -> AnyView {
    let here = Memo::new(move |_| dock::placed(session, PANEL).filter(|placed| placed.side == side));
    view! { <Show when=move || here.with(Option::is_some)>{move || panel(session, side)}</Show> }.into_any()
}

/// The table and the row the panel shows.
#[derive(Clone, PartialEq)]
struct Place {
    table: Source,
    body: Area,
    row: u32,
}

impl Place {
    fn of(tables: &[Source], at: Key) -> Option<Self> {
        tables.iter().find_map(|table| {
            let body = table.body()?;
            let inside = (at.0, at.1) == (body.0.0, body.0.1) && (body.0.3..=body.1.3).contains(&at.3);
            (inside && (body.0.2..=body.1.2).contains(&at.2)).then(|| Self { table: table.clone(), body, row: at.2 })
        })
    }

    fn cell(&self, column: usize) -> Key {
        Key(self.body.0.0, self.body.0.1, self.row, self.body.0.3 + column as u32)
    }
}

fn panel(session: Session, side: DockSide) -> impl IntoView {
    let cells = session.following_with_budget::<query::Cells>(BUDGET);
    let lists = sources::lists(session);
    let tables = Memo::new(move |_| lists.get().map(|lists| lists.all).unwrap_or_default());
    let place = Memo::new(move |_| session.active().and_then(|at| tables.with(|tables| Place::of(tables, at))));
    let read = Memo::new(move |before: Option<&(u32, Vec<WorkbookCell>)>| {
        let Some(place) = place.get() else { return (0, Vec::new()) };
        let area = Area(place.cell(0), Key(place.body.1.0, place.body.1.1, place.row, place.body.1.3));
        match cells.at(Some(query::Cells { interest: Interest::Area(area) })) {
            Live::Ready(answer) => (place.row, answer.body.cells),
            _ => before.filter(|(row, _)| *row == place.row).cloned().unwrap_or_default(),
        }
    });
    // The way back from a row of another list is there until the person goes somewhere else.
    let from = session.local::<crate::links::From>().0;
    Effect::new(move |_| {
        let now = place.with(|place| place.as_ref().map(|place| place.table.name.clone()));
        if now.is_some() && from.with_untracked(|from| from.as_ref().map(|(_, _, list)| list.clone())) == now {
            from.set(None);
        }
    });
    // The fields are made anew for another table or row, and stay while their values change.
    let columns = Memo::new(move |_| place.with(|place| place.as_ref().map(|place| place.table.columns.clone()).unwrap_or_default()));
    let entering = StoredValue::new(false);
    let go = move |to: fn(&Place, Session) -> u32| {
        if let (Some(place), Some(at)) = (place.get_untracked(), session.active()) {
            let (row, rejected) = (to(&place, session), StoredValue::new(false));
            // What was typed goes in first. A value that is refused keeps its row, where it can be put right.
            dna_kit::changes::after(session, || true, move || {
                if entering.try_update_value(std::mem::take) == Some(true) {
                    rejected.set_value(true);
                }
                if !rejected.get_value() {
                    session.navigate_cell(Key(at.0, at.1, row, at.3));
                }
                Ok(())
            });
        }
    };
    let heading = move || place.get().map(|place| {
        let rows = place.body.1.2 - place.body.0.2 + 1;
        format!("Row {} of {rows}", place.row - place.body.0.2 + 1)
    });
    view! {
        <aside class="dna-row-panel" data-dnacalc="row-panel" data-panel-side=side.label() aria-label="Row panel">
            <header>
                <strong>{move || place.get().map_or_else(|| "Row".to_owned(), |place| place.table.name)}</strong>
                <span role="status">{heading}</span>
                {dock::controls(session, PANEL, side)}
            </header>
            {move || from.get().map(|(at, name, _)| view! {
                <button type="button" data-row="back" on:click=move |_| { from.set(None); session.navigate_cell(at); }>{format!("‹ Back to {name}")}</button>
            })}
            <Show when=move || place.get().is_some() fallback=|| view! {
                <p class="dna-board-note">"Select a cell in a table to see its row here."</p>
            }>
                <nav>
                    <button type="button" data-row="previous" disabled=move || place.get().is_none_or(|place| before(&place, session) == place.row)
                        on:click=move |_| go(before)>"Previous"</button>
                    <button type="button" data-row="next" disabled=move || place.get().is_none_or(|place| behind(&place, session) == place.row)
                        on:click=move |_| go(behind)>"Next"</button>
                    // Only a table says where its next row goes.
                    <Show when=move || place.get().is_some_and(|place| place.table.kind == Kind::Table)>
                        <button type="button" data-row="add"
                            on:click=move |_| if let Some(place) = place.get_untracked() { add(session, &place) }>"Add row"</button>
                    </Show>
                </nav>
                <div class="dna-row-fields">
                    {move || columns.get().into_iter().enumerate()
                        .map(|(column, name)| field(session, place, read, entering, column, name)).collect_view()}
                </div>
                {crate::links::rows(session, Memo::new(move |_| place.get().map(|place| (place.table, place.row))), tables)}
            </Show>
        </aside>
    }
}

fn field(
    session: Session, place: Memo<Option<Place>>, read: Memo<(u32, Vec<WorkbookCell>)>, entering: StoredValue<bool>, column: usize, name: String,
) -> impl IntoView {
    let at = Memo::new(move |_| place.get().map(|place| place.cell(column)));
    let cell = Memo::new(move |_| read.with(|(_, cells)| cells.iter().find(|cell| Some(cell.at) == at.get()).cloned()));
    let choices = session.following_with_budget::<query::ColumnEntries>(BUDGET);
    let allowed = Memo::new(move |_| match choices.at(at.get().map(|at| query::ColumnEntries { at, use_validation: true })) {
        Live::Ready(answer) if answer.body.validation => {
            answer.body.entries.iter().filter(|value| **value != calc_skin::RawValue::Blank).map(calc_skin::RawValue::display).collect::<Vec<_>>()
        }
        _ => Vec::new(),
    });
    let kind = Memo::new(move |_| cell.with(|cell| match cell {
        Some(cell) if cell.input.starts_with('=') || cell.spill.is_some() => "formula",
        Some(cell) if cell.mark.as_ref().is_some_and(|mark| mark.checkbox.is_some()) => "checkbox",
        _ if allowed.with(|allowed| !allowed.is_empty()) => "list",
        // A field of one line would take the line breaks out.
        Some(cell) if cell.input.contains('\n') => "lines",
        _ => "text",
    }));
    let text = move || cell.with(|cell| cell.as_ref().map(|cell| cell.text.clone()).unwrap_or_default());
    let fill = move || cell.with(|cell| cell.as_ref().and_then(|cell| cell.conditional_fill.or(cell.solid_fill)))
        .map(|[red, green, blue]| format!("rgb({red} {green} {blue})"));
    let enter = move |entry: String| if let Some(at) = at.get_untracked() {
        submit(session, at, entry, entering);
    };
    let (label, mark) = (name.clone(), name.clone());
    view! {
        <label class="dna-row-field" style:border-inline-start-color=fill data-row-field=mark>
            <span>{name}</span>
            {move || match kind.get() {
                // The formula itself is a hover away: the Board has no formula bar.
                "formula" => view! { <output title=move || cell.with(|cell| cell.as_ref().map(|cell| cell.input.clone()))>{text}</output> }.into_any(),
                "checkbox" => view! {
                    <input type="checkbox"
                        prop:checked=move || cell.with(|cell| cell.as_ref().and_then(|cell| cell.mark.as_ref()?.checkbox)).unwrap_or(false)
                        on:change=move |event| enter(if event_target_checked(&event) { "TRUE" } else { "FALSE" }.into()) />
                }.into_any(),
                "list" => view! {
                    <select on:change=move |event| enter(event_target_value(&event))>
                        {move || {
                            let own = text();
                            let other = (!allowed.with(|allowed| allowed.contains(&own)))
                                .then(|| view! { <option value=own.clone() prop:selected=true>{own.clone()}</option> });
                            let all = allowed.get().into_iter().map(|value| {
                                let selected = value == own;
                                view! { <option value=value.clone() prop:selected=selected>{value.clone()}</option> }
                            }).collect_view();
                            view! { {other}{all} }
                        }}
                    </select>
                }.into_any(),
                "lines" => view! {
                    <textarea rows="4" aria-label=label.clone() prop:value=move || cell.with(|cell| cell.as_ref().map(|cell| cell.input.clone()))
                        on:change=move |event| enter(event_target_value(&event))></textarea>
                }.into_any(),
                // The value as the cell shows it. With the keyboard in the field it is the text the cell would
                // edit, so that a rounded value on show is not entered in place of the exact one.
                _ => view! {
                    <input type="text" aria-label=label.clone() prop:value=text
                        on:focus=move |event| set_text(&event, &cell.with_untracked(|cell| cell.as_ref().map(|cell| cell.input.clone())).unwrap_or_default())
                        on:blur=move |event| set_text(&event, &untrack(text))
                        on:change=move |event| enter(event_target_value(&event)) />
                }.into_any(),
            }}
        </label>
    }
}

fn set_text(event: &leptos::web_sys::FocusEvent, text: &str) {
    event_target::<leptos::web_sys::HtmlInputElement>(event).set_value(text);
}

fn submit(session: Session, at: Key, text: String, entering: StoredValue<bool>) {
    if let Some(batch) = batch(session, None, ModelChange::Enter { at, text, over: false }) {
        entering.set_value(true);
        session.submit_then(batch, move || { entering.try_set_value(false); });
    }
}

/// The row before this one and the row after it: of the table, or of the cards that a filter of the Board leaves.
fn before(place: &Place, session: Session) -> u32 {
    let near = |rows: &[u32]| rows.iter().copied().filter(|row| *row < place.row).max();
    filtered(place, session, near).unwrap_or_else(|| Some(place.row - 1).filter(|row| *row >= place.body.0.2)).unwrap_or(place.row)
}

fn behind(place: &Place, session: Session) -> u32 {
    let near = |rows: &[u32]| rows.iter().copied().filter(|row| *row > place.row).min();
    filtered(place, session, near).unwrap_or_else(|| Some(place.row + 1).filter(|row| *row <= place.body.1.2)).unwrap_or(place.row)
}

fn filtered(place: &Place, session: Session, near: impl Fn(&[u32]) -> Option<u32>) -> Option<Option<u32>> {
    session.local::<State>().filtered.with(|rows| rows.as_ref().filter(|(name, _)| *name == place.table.name).map(|(_, rows)| near(rows)))
}

/// Adds a row under the last one and goes to it. A table without totals takes in the row under it, as when its
/// corner is dragged, so nothing else on the sheet moves.
fn add(session: Session, place: &Place) {
    let Area(Key(slot, generation, _, first), Key(_, _, last, _)) = place.body;
    let at = Key(slot, generation, last, first);
    let change = if place.table.totals == 0 {
        let Area(top, end) = place.table.area;
        ModelChange::ChangeTable { at, change: TableEdit::Resize(Area(top, Key(end.0, end.1, end.2 + 1, end.3))) }
    } else {
        ModelChange::ShiftTable { selected: Area(at, at), shift: TableShift::RowBelow }
    };
    if let Some(batch) = batch(session, Some("Add row"), change) {
        session.submit_then(batch, move || session.navigate_cell(Key(slot, generation, last + 1, first)));
    }
}

fn batch(session: Session, label: Option<&str>, change: ModelChange) -> Option<Batch> {
    let stamp = session.stamp()?;
    Some(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: vec![],
        selection_seq: None,
        label: label.map(str::to_owned),
        changes: vec![Change::Model(change)],
    })
}

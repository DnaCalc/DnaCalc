//! Watch Window: the cells that the workbook watches, on any worksheet, with what they hold now. Microsoft describes it
//! in "Watch a formula and its result by using the Watch Window" (support.microsoft.com). The workbook keeps the cells.

use calc_skin::{ModelChange, WatchedCell, address, grid::{Key, Sheet}, query};
use dna_kit::{
    Invocation, Live, Session, ViewCommand,
    commands::{CommandId, StateBinding},
    note_display::WatchDisplay,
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

/// The rows chosen after a click on `at`: that one alone, or with Ctrl the others too.
fn choose(chosen: &mut Vec<Key>, at: Key, more: bool) {
    let held = chosen.contains(&at);
    if !more {
        chosen.clear();
        chosen.push(at);
    } else if held {
        chosen.retain(|other| *other != at);
    } else {
        chosen.push(at);
    }
}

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

fn pane(session: Session) -> AnyView {
    let watched = session.following::<query::WatchedCellsOf>();
    let chosen = RwSignal::new(Vec::<Key>::new());
    let add = move |_| {
        let _ = session.run(&Invocation { command: CommandId::new("classic.add-watch"), args: serde_json::Value::Null });
    };
    view! {
        <aside class="dna-selection-pane dna-watch-pane" aria-label="Watch Window" data-dnacalc="watch-window">
            <header>
                <h2>"Watch Window"</h2>
                <button type="button" aria-label="Close Watch Window" data-dnacalc="watch-window-close"
                    on:click=move |_| toggle(session)>"×"</button>
            </header>
            <div class="dna-watch-tools">
                <button type="button" data-dnacalc="watch-add" on:click=add>"Add Watch…"</button>
                <button type="button" data-dnacalc="watch-delete" disabled=move || chosen.with(Vec::is_empty)
                    on:click=move |_| remove(session, chosen)>"Delete Watch"</button>
            </div>
            {move || match watched.at(Some(query::WatchedCellsOf {})) {
                Live::Ready(answer) if answer.body.cells.is_empty() => view! { <p>"No cell is watched."</p> }.into_any(),
                Live::Ready(answer) => table(session, answer.body.cells, chosen),
                Live::Refused(reason) => view! { <p role="alert">{dna_kit::refusal_text(reason)}</p> }.into_any(),
                _ => view! { <p>"Reading the watched cells…"</p> }.into_any(),
            }}
        </aside>
    }
    .into_any()
}

fn table(session: Session, cells: Vec<WatchedCell>, chosen: RwSignal<Vec<Key>>) -> AnyView {
    let summary = session.summary();
    let book = summary.as_ref().map(|summary| summary.name.clone()).unwrap_or_default();
    let tab = move |at: Key| {
        summary.as_ref()
            .and_then(|summary| summary.sheets.iter().find(|tab| tab.sheet == Sheet(at.0, at.1)))
            .map(|tab| tab.name.clone())
            .unwrap_or_default()
    };
    view! {
        <table>
            <thead><tr>{["Book", "Sheet", "Name", "Cell", "Value", "Formula"].map(|name| view! { <th scope="col">{name}</th> })}</tr></thead>
            <tbody>{cells.into_iter().map(|cell| {
                let at = cell.at;
                let place = address::address(at.2, at.3);
                let mark = place.clone();
                view! {
                    <tr tabindex="0" data-watch=mark
                        aria-selected=move || chosen.with(|chosen| chosen.contains(&at)).to_string()
                        on:click=move |event| chosen.update(|chosen| choose(chosen, at, event.ctrl_key() || event.meta_key()))
                        on:dblclick=move |_| session.navigate_cell(at)
                        on:keydown=move |event| match event.key().as_str() {
                            "Enter" => session.navigate_cell(at),
                            " " => {
                                event.prevent_default();
                                chosen.update(|chosen| choose(chosen, at, true));
                            }
                            "Delete" => remove(session, chosen),
                            _ => {}
                        }>
                        <td>{book.clone()}</td>
                        <td>{tab(at)}</td>
                        <td>{cell.name}</td>
                        <td>{place}</td>
                        <td>{cell.value}</td>
                        <td>{cell.formula}</td>
                    </tr>
                }
            }).collect_view()}</tbody>
        </table>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__a_click_chooses_one_watch_and_ctrl_several() {
        let [one, two] = [Key(0, 1, 1, 1), Key(0, 1, 2, 1)];
        let mut chosen = Vec::new();
        choose(&mut chosen, one, false);
        choose(&mut chosen, two, true);
        assert_eq!(chosen, [one, two]);
        choose(&mut chosen, one, true);
        assert_eq!(chosen, [two]);
        choose(&mut chosen, one, false);
        assert_eq!(chosen, [one]);
    }
}

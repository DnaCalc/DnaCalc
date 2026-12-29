//! Where a board begins in a workbook without a list: ready boards, and one with lanes of the person's own. Each is an
//! ordinary Excel table with a list of allowed values, so the workbook is the same in Excel.

use crate::reading::Reading;
use crate::state::{BOARDS, Setting, Spot, State};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Change, ModelChange, ValidationAllow, ValidationRule};
use dna_kit::Session;
use dna_kit::changes::{enter, in_turn, on_new_sheet, once_shown, told};
use leptos::prelude::*;

struct Ready {
    id: &'static str,
    name: &'static str,
    what: &'static str,
    columns: &'static [&'static str],
    lanes: &'static [&'static str],
    total: Option<&'static str>,
}

const READY: [Ready; 3] = [
    Ready { id: "tasks", name: "Tasks", what: "Work to do, by how far it is", columns: &["Task", "Status", "Owner", "Due"], lanes: &["To do", "Doing", "Done"], total: None },
    Ready {
        id: "sales", name: "Sales", what: "Deals by stage, with their value added up",
        columns: &["Deal", "Stage", "Company", "Value", "Closes"], lanes: &["Lead", "Proposal", "Negotiation", "Won", "Lost"], total: Some("Value"),
    },
    Ready { id: "kanban", name: "Kanban", what: "Work that flows from an idea to done", columns: &["Card", "Status", "Type", "Owner", "Due"], lanes: &["Backlog", "Ready", "In progress", "Review", "Done"], total: None },
];

/// A name for a table that Excel allows and no list has.
fn free_name(name: &str, taken: &[String]) -> String {
    let mut own: String = name.chars().map(|letter| if letter.is_alphanumeric() || letter == '_' { letter } else { '_' }).collect();
    if !own.starts_with(|first: char| first.is_alphabetic() || first == '_') || own.len() < 4 {
        own = format!("Board_{own}");
    }
    let free = |name: &str| !taken.iter().any(|own| own.eq_ignore_ascii_case(name));
    if free(&own) { own } else { (2_u32..).map(|number| format!("{own}_{number}")).find(|name| free(name)).expect("a free name") }
}

/// The lanes as a person typed them, with commas or lines between.
fn lanes_of(text: &str) -> Vec<String> {
    let mut lanes: Vec<String> = Vec::new();
    for lane in text.split([',', '\n', ';']).map(str::trim).filter(|lane| !lane.is_empty()) {
        if !lanes.iter().any(|own| crate::model::same(own, lane)) {
            lanes.push(lane.into());
        }
    }
    lanes
}

fn at(sheet: Sheet, row: u32, column: usize) -> Key {
    Key(sheet.0, sheet.1, row, column as u32 + 1)
}

/// The changes that make the table of a board, in order. The list of allowed values and the table are each a change of
/// their own in the workbook.
fn steps(sheet: Sheet, name: String, columns: &[String], lanes: &[String]) -> Vec<Vec<Change>> {
    let heads = columns.iter().enumerate().map(|(column, name)| enter(at(sheet, 1, column), name.clone())).collect();
    let allowed = ModelChange::SetValidationRule {
        selected: Area(at(sheet, 2, 1), at(sheet, 2, 1)),
        rule: Box::new(ValidationRule { allow: ValidationAllow::List, first: lanes.join(","), ..ValidationRule::default() }),
    };
    let table = ModelChange::CreateTable {
        selected: Area(at(sheet, 1, 0), at(sheet, 2, columns.len() - 1)), headers: true, style: None, name: Some(name),
    };
    vec![heads, vec![Change::Model(allowed)], vec![Change::Model(table)]]
}

fn make(session: Session, state: State, reading: Reading, name: &str, columns: Vec<String>, lanes: Vec<String>, total: Option<&str>) -> Result<(), String> {
    if lanes.len() < 2 {
        return Err("Type at least two lanes, with a comma between them.".into());
    }
    let lists = reading.lists.get_untracked().ok_or("The workbook is still being read.")?;
    let taken: Vec<_> = lists.all.iter().map(|list| list.name.clone()).collect();
    let own = free_name(name, &taken);
    let first: Spot = (lanes[0].clone(), String::new());
    let (table_name, setting) = (own.clone(), Setting { total: total.map(str::to_owned), ..Setting::default() });
    // The first card can be typed as soon as the board is there.
    let then = move || {
        state.choose(table_name.clone());
        if setting != Setting::default() {
            state.boards.update(|boards| { boards.insert(table_name, setting); });
        }
        state.keep(session);
        state.draft.set(String::new());
        state.adding.set(Some(first));
    };
    let label = "Make a board";
    match session.active_sheet().filter(|sheet| lists.empty.contains(sheet)).or_else(|| lists.empty.first().copied()) {
        Some(sheet) => in_turn(session, label, steps(sheet, own, &columns, &lanes), Box::new(then)),
        None => {
            let heads = columns.clone();
            // The new worksheet comes with its headers. The next steps are for that one, whichever is in front.
            let made = StoredValue::new(None);
            let rest = once_shown(session, move || {
                let sheet = made.get_value().ok_or("The new worksheet is not there.")?;
                in_turn(session, label, steps(sheet, own, &columns, &lanes).split_off(1), Box::new(then))
            });
            on_new_sheet(session, name, label, move |sheet, _| {
                made.set_value(Some(sheet));
                steps(sheet, String::new(), &heads, &[]).swap_remove(0)
            }, rest)
        }
    }
}

pub(crate) fn page(session: Session, state: State, reading: Reading) -> impl IntoView {
    let none = Memo::new(move |_| reading.lists.with(|lists| lists.as_ref().is_none_or(|lists| lists.all.is_empty())));
    let lists = Memo::new(move |_| reading.lists.with(|lists| lists.as_ref().map(|lists| lists.all.iter().map(|list| list.name.clone()).collect::<Vec<_>>())).unwrap_or_default());
    let writable = crate::edits::writable(session);
    let (name, lanes) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let own = move || {
        let called = Some(name.get_untracked().trim().to_owned()).filter(|name| !name.is_empty()).unwrap_or_else(|| "Board".into());
        let columns = ["Name", "Status", "Notes"].map(str::to_owned).to_vec();
        told(session, make(session, state, reading, &called, columns, lanes_of(&lanes.get_untracked()), None));
    };
    let key = move |event: leptos::web_sys::KeyboardEvent| {
        event.stop_propagation();
        if event.key() == "Enter" {
            event.prevent_default();
            own();
        }
    };
    view! {
        <div class="dna-board-start" data-board="start">
            <div class="dna-board-heading"><h2>"Start a board"</h2>{(!state.own).then(|| dna_kit::kept::switcher(session, BOARDS))}</div>
            <p>{move || if none.get() {
                "A board shows the rows of a list as cards, in lanes by status or by any other column. This workbook has no list yet."
            } else {
                "A board shows the rows of a list as cards, in lanes by status or by any other column. A new list is an Excel table on a worksheet of its own, or on one that is empty."
            }}</p>
            {move || lists.with(|lists| !lists.is_empty()).then(|| view! {
                <div class="dna-board-lists" role="group" aria-label="Lists in this workbook">
                    <span>"Show a list that is in the workbook:"</span>
                    {lists.get().into_iter().map(|name| view! {
                        <button type="button" data-board-list=name.clone() on:click=move |_| { state.choose(name.clone()); state.keep(session); }>{name.clone()}</button>
                    }).collect_view()}
                </div>
                <h3>"Or make a new one"</h3>
            })}
            {writable.then(|| view! {
                <div class="dna-board-ready">
                    {READY.iter().map(|ready| view! {
                        <button type="button" data-board-ready=ready.id on:click=move |_| told(session, make(
                            session, state, reading, ready.name, ready.columns.iter().map(|&name| name.into()).collect(),
                            ready.lanes.iter().map(|&lane| lane.into()).collect(), ready.total,
                        ))>
                            <span class="dna-board-picture" aria-hidden="true">
                                {ready.lanes.iter().enumerate().map(|(at, _)| view! { <i>{(0..3 - (at * 2) % 3).map(|_| view! { <b></b> }).collect_view()}</i> }).collect_view()}
                            </span>
                            <strong>{ready.name}</strong>
                            <span>{ready.what}</span>
                            <small>{ready.lanes.join(", ")}</small>
                        </button>
                    }).collect_view()}
                </div>
                <fieldset class="dna-board-own">
                    <legend>"Lanes of your own"</legend>
                    <label>"Name" <input type="text" data-board="own-name" placeholder="Board" on:keydown=key
                        on:input=move |event| name.set(event_target_value(&event)) /></label>
                    <label>"Lanes" <input type="text" data-board="own-lanes" placeholder="Idea, Draft, Review, Published" on:keydown=key
                        on:input=move |event| lanes.set(event_target_value(&event)) /></label>
                    <button type="button" data-board="own-make" on:click=move |_| own()>"Make this board"</button>
                </fieldset>
            })}
            <p class="dna-board-aside">
                "A list that is on a worksheet comes up here by itself: headers in one row, and the rows under it. It needs no table."
            </p>
            {move || (!none.get() && !state.unset.get()).then(|| view! {
                <button type="button" class="dna-board-quiet" data-board="back" on:click=move |_| state.back()>"Back to the board"</button>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn typed_lanes_and_names_fit_excel() {
        assert_eq!(lanes_of(" Idea, Draft,,draft\nDone "), ["Idea", "Draft", "Done"]);
        let taken = ["Tasks".to_owned(), "tasks_2".into()];
        assert_eq!((free_name("Tasks", &taken), free_name("My plan", &taken), free_name("Q1", &taken)), ("Tasks_3".into(), "My_plan".into(), "Board_Q1".into()));
    }
}

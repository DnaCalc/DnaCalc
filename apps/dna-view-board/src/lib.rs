//! Board: the rows of any list as cards, in a lane for each value of a column.
//!
//! The board is a public block, so a page or a view document can place it too. The view is one declaration
//! that places the block. Moving a card enters one value in the row's own cell, like typing it there.

mod edits;
mod figures;
mod lanes;
mod links;
mod model;
mod overview;
mod reading;
mod row;
mod sources;
mod setup;
mod start;
mod state;
mod tools;

use calc_skin::{Selection, SourceRef};
use dna_kit::page::blocks::{BlockFocus, BlockSpec, Region, SlotSpec, SourceKind, props};
use dna_kit::view::{Located, PartContext};
use dna_kit::{Composition, Live, Registry, Session, StripContents, ViewCommand, ViewLayout};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;
use serde_json::json;
use state::{Named, State};

pub const ID: &str = "board";

const COMPOSITION: Composition = Composition {
    id: ID,
    title: "Board",
    profile: "excel-365-win-en-us",
    layout: ViewLayout { stage: &[ID], strip: StripContents::General, contributions: &[], ribbon: false, own_entry: true },
    key_tips: None,
    panel: None,
};

pub fn install(registry: &mut Registry) {
    let mut spec = BlockSpec::new(ID, "Board", &[Region::Stage, Region::Page])
        .states(&["loading", "no-table", "ready"])
        .focus(BlockFocus::Tab)
        .capability("write", false, "Cards are shown and cannot be moved")
        .example(json!({}), json!({ "table": "Jobs", "group": "Status", "total": "Value" }));
    spec.props_schema = props(
        &[("label", "string"), ("table", "string"), ("group", "string"), ("across", "string"), ("total", "string"), ("moves", "boolean")], &[],
    );
    spec.slots = vec![SlotSpec::read("rows", SourceKind::Rows).optional()];
    registry.block(spec, |part| board(part).into_any());
    registry.block_commands(ID, |scope, session| commands(scope, session, session.local()));
    registry.block_cancel(ID, |session| cancel(session, session.local()));
    registry.block_locate(ID, |_, selection| locate(selection));
    registry.compose(COMPOSITION);
    registry.tool(row::tool());
}

fn locate(selection: &Selection) -> Located {
    if selection.active.is_some() { Located::Within { label: "Board".into() } } else { Located::Absent }
}

fn commands(id: &dna_kit::view::Scope, _: Session, state: State) -> Vec<ViewCommand> {
    vec![
        ViewCommand::new(id, "board.new-card", "Add a card", &["N"], move |_| {
            if state.source.with_untracked(|name| name.as_deref().is_none_or(str::is_empty)) {
                return Err("Choose or make a list first.".into());
            }
            if state.source.with_untracked(|name| name.as_ref().and_then(|name| state.boards.with_untracked(|boards| boards.get(name).map(|setting| setting.fixed.new)))) == Some(true) {
                return Err("Adding cards is switched off for this board. Cards, in the bar above, switches it on.".into());
            }
            let here = state.here.get_untracked().unwrap_or_default();
            if [&here.0, &here.1].iter().any(|name| *name == reading::OTHER) {
                return Err("The card you chose stands under more values, and a new card needs one value. Use + Card at the end of a lane.".into());
            }
            state.overview.set(false);
            state.draft.set(String::new());
            // Without a card that has the keyboard, the first lane takes it.
            state.adding.set(Some(here));
            Ok(())
        }).when("writable"),
        ViewCommand::new(id, "board.find", "Find cards", &["/"], move |_| {
            state.find.update(|find| *find += 1);
            Ok(())
        }),
        ViewCommand::new(id, "board.columns", "Overview of the columns", &["C"], move |_| {
            state.overview.update(|overview| *overview = !*overview);
            Ok(())
        }),
    ]
}

/// Escape leaves what is open on the board, the last opened first.
fn cancel(session: Session, state: State) -> bool {
    if session.view().0 != ID {
        return false;
    }
    if state.adding.get_untracked().is_some() {
        state.adding.set(None);
    } else if state.naming_lane.get_untracked() {
        state.naming_lane.set(false);
    } else if state.overview.get_untracked() {
        state.overview.set(false);
    } else if state.only.with_untracked(|only| !only.all()) {
        state.only.set(model::Only::default());
    } else {
        return false;
    }
    true
}

fn board(mut part: PartContext) -> impl IntoView {
    let session = part.session;
    let given = |name: &str| part.props.get(name).and_then(|value| value.as_str()).map(str::to_owned);
    // A page can show a board whose cards and values stay as they are.
    let still = part.props.get("moves").and_then(|value| value.as_bool()) == Some(false);
    let stays = state::Fixed { cards: still, new: still, values: still };
    // A board on a page has its choices from the page, and a page can have several.
    let state = match (part.bind.remove("rows"), given("table")) {
        (Some(rows), _) => {
            let state = State { own: true, ..State::default() };
            bound(session, state, rows, given("group"), stays);
            state
        }
        (None, Some(table)) => {
            let state = State { own: true, ..State::default() };
            let named = |name: &str| given(name).map(|column| Named { column, month: false });
            let setting = state::Setting { lanes: named("group"), bands: named("across"), total: given("total"), fixed: stays, ..Default::default() };
            state.boards.update(|boards| { boards.insert(table.clone(), setting); });
            state.source.set(Some(table));
            state
        }
        (None, None) => {
            let state = session.local::<State>();
            state::follow(session, state);
            state
        }
    };
    // A workbook without a board is asked about first: not every workbook has use for one.
    let fresh = Memo::new(move |_| state.fresh(session));
    state.asks.set(fresh.get_untracked() != Some(false));
    Effect::new(move |_| {
        let asks = fresh.get() != Some(false);
        if state.asks.get_untracked() != asks {
            state.asks.set(asks);
        }
    });
    let reading = reading::follow(session, state);
    provide_context(figures::follow(session, state, reading));
    let empty = Memo::new(move |_| reading.lists.with(|lists| lists.as_ref().map(|lists| lists.all.is_empty())));
    let making = Memo::new(move |_| fresh.get() == Some(true) || empty.get() == Some(true) || state.source.with(|name| name.as_deref() == Some("")));
    let over = Memo::new(move |_| reading.gone.with(Option::is_none) && (state.overview.get() || reading.plan.with(Option::is_none)));
    let ready = Memo::new(move |_| reading.read.with(Option::is_some) || reading.gone.with(Option::is_some));
    let waits = session.waits_for_f9();
    view! {
        <section class="dna-board" data-dnacalc="board" aria-label=part.label tabindex="-1"
            on:focusin=move |event| {
                let card = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok()).is_some_and(|target| target.has_attribute("data-board-card"));
                if !card {
                    state.follow.set(None);
                }
            }>
            {move || match (empty.get(), making.get()) {
                (None, _) => reading_note("Reading the lists of this workbook"),
                _ if fresh.get().is_none() => reading_note("Reading the lists of this workbook"),
                (_, true) => setup::page(session, state, reading).into_any(),
                _ => view! {
                    {tools::bar(session, state, reading)}
                    {move || waits.get().then(|| view! { <p class="dna-board-waits" data-board="waits" role="status">"This workbook calculates when you press F9, and it changed since. Until then the lanes and totals can be old."</p> })}
                    {figures::head(session, state, reading)}
                    {move || match (ready.get(), over.get()) {
                        (false, _) => reading_note("Reading the list"),
                        (_, true) => overview::page(session, state, reading).into_any(),
                        _ => lanes::page(session, state, reading).into_any(),
                    }}
                }.into_any(),
            }}
        </section>
    }
}

/// Shows the table that a page is bound to, also when it gets another name, as the Board view of this workbook draws it.
fn bound(session: Session, state: State, rows: calc_skin::Bound, group: Option<String>, stays: state::Fixed) {
    let source = dna_kit::page::resolve_bound(session, rows);
    let drawn = Memo::new(move |_| match source.get() {
        Live::Ready(SourceRef::Table { name, .. }) => {
            let mut setting = state::drawn(session, state, &name).unwrap_or_default();
            if let Some(column) = &group {
                setting.lanes = Some(Named { column: column.clone(), month: false });
            }
            setting.fixed = state::Fixed {
                cards: stays.cards || setting.fixed.cards, new: stays.new || setting.fixed.new, values: stays.values || setting.fixed.values,
            };
            Some((name, setting))
        }
        _ => None,
    });
    Effect::new(move |_| if let Some((name, setting)) = drawn.get() {
        state.boards.set([(name.clone(), setting)].into());
        if state.source.with_untracked(|own| own.as_ref() != Some(&name)) {
            state.go(Some(name));
        }
    });
}

fn reading_note(text: &'static str) -> AnyView {
    view! { <p class="dna-board-note" role="status" aria-busy="true">{text}</p> }.into_any()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../../dna-shell/tests/page/mod.rs"]
mod page;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod reviewed;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod figured;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod listed;

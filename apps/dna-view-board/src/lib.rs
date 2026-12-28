//! Board: the rows of any table as cards, in one group for each value of a column.
//!
//! The board is a public block, so a page or a view document can place it too. The view is one declaration
//! that places the block. Moving a card enters one value in the row's own cell, like typing it there.

mod model;
mod row;

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Batch, Budget, Change, Evidence, Interest, ModelChange, Selection, SourceRef, TableInfo, query};
use dna_kit::page::blocks::{BlockFocus, BlockSpec, Region, props};
use dna_kit::view::{Located, PartContext};
use dna_kit::{Composition, Following, Live, Registry, Session, StripContents, ViewLayout};
use leptos::prelude::*;
use model::{Card, Counted, Group};
use serde_json::json;

pub const ID: &str = "board";

const BUDGET: Budget = Budget {
    cells: 2_000_000,
    nodes: 32_768,
    edges: 2_000_000,
    bytes: 4 * 1024 * 1024,
    millis: 5_000,
};

const COMPOSITION: Composition = Composition {
    id: ID,
    title: "Board",
    profile: "excel-365-win-en-us",
    layout: ViewLayout { stage: &[ID], strip: StripContents::Excel, contributions: &[], ribbon: false, own_entry: false },
    key_tips: None,
    panel: None,
};

pub fn install(registry: &mut Registry) {
    let mut spec = BlockSpec::new(ID, "Board", &[Region::Stage, Region::Page])
        .states(&["loading", "no-table", "ready"])
        .focus(BlockFocus::Tab)
        .capability("write", false, "Cards are shown and cannot be moved")
        .example(json!({}), json!({ "table": "Jobs", "group": "Status", "total": "Value" }));
    spec.props_schema =
        props(&[("label", "string"), ("table", "string"), ("group", "string"), ("total", "string")], &[]);
    registry.block(spec, |part| board(part).into_any());
    registry.block_locate(ID, |_, selection| locate(selection));
    registry.compose(COMPOSITION);
    registry.tool(row::tool());
}

fn locate(selection: &Selection) -> Located {
    if selection.active.is_some() { Located::Within { label: "Board".into() } } else { Located::Absent }
}

/// What the person chose on the board. It belongs to the window, not to the workbook.
#[derive(Clone, Copy)]
struct State {
    table: RwSignal<Option<String>>,
    group: RwSignal<Option<String>>,
    total: RwSignal<Option<String>>,
    /// The values of the groups seen, for the column they belong to.
    known: StoredValue<Option<(String, String, Vec<(String, String)>)>>,
    dragging: RwSignal<Option<u32>>,
    /// The row whose card takes the keyboard when it is drawn again.
    follow: RwSignal<Option<u32>>,
}

/// The board as it is drawn.
#[derive(Clone, PartialEq)]
struct Shown {
    table: TableInfo,
    body: Area,
    cards: Vec<Card>,
    numbers: Vec<usize>,
    model: calc_skin::Revision,
    /// It is a named list and not a table of the workbook.
    list: bool,
}

impl Shown {
    fn column(&self, name: &str) -> Option<usize> {
        self.table.columns.iter().position(|column| column.eq_ignore_ascii_case(name))
    }

    /// Whether the table has more rows than the board has cards.
    fn long(&self) -> bool {
        self.body.1.2 - self.body.0.2 >= model::ROWS
    }

    fn cell(&self, row: u32, column: usize) -> Key {
        let first = self.body.0;
        Key(first.0, first.1, row, first.3 + column as u32)
    }
}

fn found<T>(evidence: Evidence<T>) -> Option<T> {
    match evidence {
        Evidence::Derived { body, .. } | Evidence::Observed { body, .. } => Some(body),
        Evidence::Unavailable { .. } => None,
    }
}

/// The number format of a cell, once it is known.
fn format_of(formats: Following<query::CellFormatFor>, at: Key) -> Option<String> {
    match formats.at(Some(query::CellFormatFor { areas: vec![Area(at, at)], active: at })) {
        Live::Ready(facts) => Some(facts.body.common.number_format.unwrap_or_else(|| "General".into())),
        _ => None,
    }
}

/// The most names whose cell is looked at for a list that a formula spills there.
const NAMES: usize = 8;

type Spills = Vec<Following<query::Cells>>;

fn spills(session: Session) -> Spills {
    (0..NAMES).map(|_| session.following_with_budget::<query::Cells>(BUDGET)).collect()
}

/// What a board or a row can come from: the workbook's tables, then its names that cover a list. A name can stand
/// for the list a formula spills: the structure gives its first cell, and that cell says how far the list goes.
fn sources(structure: calc_skin::Structure, spills: &Spills) -> Vec<TableInfo> {
    let (spilled, wide): (Vec<_>, Vec<_>) = structure.ports.into_iter().partition(|port| port.spill);
    let mut lists: Vec<_> = wide.iter().filter_map(model::named).collect();
    let mut spilled = spilled.into_iter();
    for read in spills {
        let port = spilled.next();
        let area = port.as_ref().map(|port| port.area);
        if let (Live::Ready(answer), Some(mut port)) = (read.at(area.map(|area| query::Cells { interest: Interest::Area(area) })), port)
            && let Some(calc_skin::SpillExtent::Filled(area)) = answer.body.cells.first().and_then(|cell| cell.spill.as_ref())
        {
            port.area = *area;
            lists.extend(model::named(&port));
        }
    }
    lists.retain(|list| !structure.tables.iter().any(|table| table.name.eq_ignore_ascii_case(&list.name)));
    structure.tables.into_iter().chain(lists).collect()
}

fn board(part: PartContext) -> impl IntoView {
    let session = part.session;
    let given = |name: &str| part.props.get(name).and_then(|value| value.as_str()).map(str::to_owned);
    let state = State {
        table: RwSignal::new(given("table")),
        group: RwSignal::new(given("group")),
        total: RwSignal::new(given("total")),
        known: StoredValue::new(None),
        dragging: RwSignal::new(None),
        follow: RwSignal::new(None),
    };
    let structure = session.following_with_budget::<query::StructureOf>(BUDGET);
    let cells = session.following_with_budget::<query::Cells>(BUDGET);
    let choices = session.following_with_budget::<query::ColumnEntries>(BUDGET);
    let whole = session.following_with_budget::<query::EvaluateDraftPart>(BUDGET);
    let formats = session.following::<query::CellFormatFor>();
    let spills = spills(session);

    // What was last read stays while the next answer is on its way, so the board does not blink at a move.
    let tables = Memo::new(move |before: Option<&Option<Vec<TableInfo>>>| {
        match structure.at(Some(query::StructureOf { scope: SourceRef::Workbook })) {
            Live::Ready(answer) => found(answer.body).map(|structure| sources(structure, &spills)),
            _ => before.cloned().flatten(),
        }
    });
    // The chosen table, else the one on the active sheet, else the first.
    let table = Memo::new(move |_| {
        let tables = tables.get()?;
        let sheet = session.active_sheet();
        let chosen = state.table.get();
        tables.iter().find(|table| chosen.as_ref().is_some_and(|name| name.eq_ignore_ascii_case(&table.name)))
            .or_else(|| tables.iter().find(|table| sheet == Some(Sheet(table.area.0.0, table.area.0.1))))
            .or_else(|| tables.first())
            .cloned()
    });
    let shown = Memo::new(move |before: Option<&Option<Shown>>| {
        let mut table = table.get()?;
        let body = model::body(&table)?;
        let list = table.columns.is_empty();
        let drawn = model::drawn(body);
        let area = if list { Area(table.area.0, drawn.1) } else { drawn };
        match cells.at(Some(query::Cells { interest: Interest::Area(area) })) {
            Live::Ready(answer) => {
                let mut read = answer.body.cells;
                if list {
                    table.columns = model::headers(table.area, &read);
                    read.retain(|cell| cell.at.2 >= body.0.2);
                }
                Some(Shown {
                    cards: model::cards(&table, &read),
                    numbers: model::numbers(&table, &read),
                    model: answer.stamp.model,
                    table,
                    body,
                    list,
                })
            }
            _ => before.cloned().flatten().filter(|before| before.table.name == table.name),
        }
    });
    let group = Memo::new(move |_| {
        let shown = shown.get()?;
        state.group.get().and_then(|name| shown.column(&name))
            .or_else(|| model::suggested(&shown.cards, shown.table.columns.len(), shown.list))
    });
    // The values the column's own list allows, so that a step no row has yet is a group too.
    let allowed = Memo::new(move |_| {
        let at = shown.get().zip(group.get()).map(|(shown, column)| shown.cell(shown.body.0.2, column));
        match choices.at(at.map(|at| query::ColumnEntries { at, use_validation: true })) {
            Live::Ready(answer) if answer.body.validation => {
                answer.body.entries.iter().map(calc_skin::RawValue::display).collect::<Vec<_>>()
            }
            _ => Vec::new(),
        }
    });
    // A long table has more rows than cards. The engine says which values its column holds and how often.
    let counted = Memo::new(move |before: Option<&(Option<String>, Vec<Counted>)>| {
        let asked = shown.get().zip(group.get()).filter(|(shown, _)| shown.long()).and_then(|(shown, column)| {
            let at = shown.cell(shown.body.0.2, column);
            let formula = model::counts(&shown.table, shown.list, column, &format_of(formats, at)?);
            Some((at, formula))
        });
        let Some((at, formula)) = asked else { return (None, Vec::new()) };
        let len = formula.encode_utf16().count() - 1;
        let answer = match whole.at(Some(query::EvaluateDraftPart { at, formula: formula.clone(), start: 1, len })) {
            Live::Ready(answer) => model::counted(&answer.body.literal),
            _ => before.filter(|(own, _)| own.as_ref() == Some(&formula)).map(|(_, counted)| counted.clone()).unwrap_or_default(),
        };
        (Some(formula), answer)
    });
    let groups = Memo::new(move |_| {
        let (Some(shown), Some(column)) = (shown.get(), group.get()) else { return Vec::new() };
        let key = (shown.table.name.clone(), shown.table.columns[column].clone());
        let before = state.known.get_value()
            .filter(|(table, column, _)| (table, column) == (&key.0, &key.1))
            .map_or_else(Vec::new, |(_, _, known)| known);
        // The column's own list comes first, in its order: its author wrote the steps that way.
        let mut known: Vec<_> = allowed.get().into_iter().map(|text| (text.clone(), text)).collect();
        for (text, entry) in before {
            if !known.iter().any(|(own, _)| own.eq_ignore_ascii_case(&text)) {
                known.push((text, entry));
            }
        }
        let groups = model::groups(&shown.cards, column, &known, &counted.get().1);
        let seen = groups.iter().map(|group| (group.text.clone(), group.entry.clone())).collect();
        state.known.set_value(Some((key.0, key.1, seen)));
        groups
    });
    view! {
        <section class="dna-board" data-dnacalc="board" aria-label=part.label tabindex="-1">
            {move || match (tables.get(), shown.get()) {
                (Some(tables), _) if tables.is_empty() => view! {
                    <p class="dna-board-note" role="status">
                        "This workbook has no table. Select a list on a sheet and choose Insert, Table to see it as a board."
                    </p>
                }.into_any(),
                (Some(tables), Some(shown)) => view! {
                    {tools(session, state, tables, shown.clone(), group)}
                    {lanes(session, state, shown, group, groups)}
                }.into_any(),
                _ => view! { <p class="dna-board-note" role="status" aria-busy="true">"Reading the tables"</p> }.into_any(),
            }}
        </section>
    }
}

fn tools(session: Session, state: State, tables: Vec<TableInfo>, shown: Shown, group: Memo<Option<usize>>) -> impl IntoView {
    let columns = shown.table.columns.clone();
    let body = shown.body;
    let rows = u64::from(body.1.2 - body.0.2) + 1;
    let own = shown.table.name.clone();
    let numbers: Vec<_> = shown.numbers.iter().map(|column| columns[*column].clone()).collect();
    view! {
        <div class="dna-board-tools">
            <label>"Table "
                <select data-board="table" on:change=move |event| {
                    state.group.set(None);
                    state.total.set(None);
                    state.table.set(Some(event_target_value(&event)));
                }>
                    {tables.into_iter().map(|table| {
                        let selected = table.name == own;
                        view! { <option value=table.name.clone() selected=selected>{table.name.clone()}</option> }
                    }).collect_view()}
                </select>
            </label>
            <label>"Groups from "
                <select data-board="group" on:change=move |event| state.group.set(Some(event_target_value(&event)))>
                    {move || {
                        let chosen = group.get();
                        let none = chosen.is_none().then(|| view! { <option value="" selected=true>"Choose a column"</option> });
                        let all = columns.iter().enumerate().map(|(index, column)| view! {
                            <option value=column.clone() selected=chosen == Some(index)>{column.clone()}</option>
                        }).collect_view();
                        view! { {none}{all} }
                    }}
                </select>
            </label>
            {(!numbers.is_empty()).then(|| view! {
                <label>"Total of "
                    <select data-board="total" on:change=move |event| {
                        state.total.set(Some(event_target_value(&event)).filter(|name| !name.is_empty()));
                    }>
                        <option value="">"None"</option>
                        {numbers.into_iter().map(|name| {
                            let chosen = state.total.get_untracked().as_ref() == Some(&name);
                            view! { <option value=name.clone() selected=chosen>{name.clone()}</option> }
                        }).collect_view()}
                    </select>
                </label>
            })}
            <button type="button" data-board="row-panel" aria-pressed=move || row::shown(session).to_string()
                on:click=move |_| row::toggle(session)>"Row panel"</button>
            {(rows > u64::from(model::ROWS)).then(|| view! {
                <span class="dna-board-more" role="status">
                    {format!("Cards for the first {} of {rows} rows. Counts and totals are for all rows.", model::ROWS)}
                </span>
            })}
        </div>
    }
}

fn lanes(session: Session, state: State, shown: Shown, group: Memo<Option<usize>>, groups: Memo<Vec<Group>>) -> impl IntoView {
    move || {
        let Some(column) = group.get() else {
            return view! { <p class="dna-board-note" role="status">"Choose the column that says which group a row is in."</p> }.into_any();
        };
        let all = groups.get();
        let fixed = shown.cards.iter().any(|card| card.fields[column].formula);
        let lanes = all.iter().enumerate().map(|(index, group)| lane(session, state, &shown, column, fixed, &all, index, group)).collect_view();
        view! {
            {fixed.then(|| view! {
                <p class="dna-board-note" role="status">
                    {if shown.list {
                        format!("{} comes from a formula, so its cards cannot be moved here.", shown.table.name)
                    } else {
                        format!("{} is worked out by a formula, so the cards move by themselves when its inputs change.", shown.table.columns[column])
                    }}
                </p>
            })}
            <div class="dna-board-lanes">{lanes}</div>
        }.into_any()
    }
}

#[allow(clippy::too_many_arguments)]
fn lane(
    session: Session, state: State, shown: &Shown, column: usize, fixed: bool, all: &[Group], index: usize, group: &Group,
) -> impl IntoView + use<> {
    let label = if group.text.is_empty() { "(Blank)".to_owned() } else { group.text.clone() };
    let (name, title) = (label.clone(), label.clone());
    let count = group.count;
    let cards = group.rows.iter()
        .filter_map(|row| shown.cards.iter().find(|card| card.row == *row))
        .map(|card| self::card(session, state, shown, column, fixed, all, index, card))
        .collect_view();
    let (at, table, own) = (shown.cell(shown.body.0.2, column), shown.clone(), group.clone());
    let total = session.following_with_budget::<query::EvaluateDraftPart>(BUDGET);
    let formats = session.following::<query::CellFormatFor>();
    let worked_out = move || {
        let of = table.column(&state.total.get()?)?;
        let from = table.cell(table.body.0.2, of);
        let format = format_of(formats, from)?;
        let formula = model::total(&table.table, table.list, column, &own, of, &format)?;
        let len = formula.encode_utf16().count() - 1;
        let text = match total.at(Some(query::EvaluateDraftPart { at, formula, start: 1, len })) {
            Live::Ready(answer) => answer.body.literal.trim_matches('"').to_owned(),
            Live::Refused(reason) => dna_kit::refusal_text(reason),
            _ => "…".into(),
        };
        Some(view! { <span class="dna-board-total" data-board-total>{text}</span> })
    };
    let (target, entry) = (shown.clone(), group.entry.clone());
    let over = RwSignal::new(false);
    view! {
        <section class="dna-board-lane" class:dna-board-over=move || over.get() aria-label=name data-board-lane=title
            on:dragover=move |event| if !fixed && state.dragging.get_untracked().is_some() {
                event.prevent_default();
                over.set(true);
            }
            on:dragleave=move |_| over.set(false)
            on:drop=move |event| {
                event.prevent_default();
                over.set(false);
                if let Some(row) = state.dragging.get_untracked() {
                    state.dragging.set(None);
                    enter(session, state, &target, row, column, &entry);
                }
            }>
            <header><strong>{label}</strong><span class="dna-board-count">{count}</span>{worked_out}</header>
            {cards}
        </section>
    }
}

#[allow(clippy::too_many_arguments)]
fn card(
    session: Session, state: State, shown: &Shown, column: usize, fixed: bool, all: &[Group], index: usize, card: &Card,
) -> impl IntoView + use<> {
    let row = card.row;
    // The colour the sheet gives the group's cell, by hand or by a rule.
    let fill = card.fields[column].fill.map(|[red, green, blue]| format!("rgb({red} {green} {blue})"));
    let at = shown.cell(row, column);
    let title = usize::from(column == 0 && card.fields.len() > 1);
    let heading = card.fields[title].text.clone();
    let fields = card.fields.iter().enumerate()
        .filter(|(own, field)| *own != column && *own != title && !field.text.is_empty())
        .map(|(own, field)| view! { <dt>{shown.table.columns[own].clone()}</dt><dd>{field.text.clone()}</dd> })
        .collect_view();
    let active = Memo::new(move |_| session.active().is_some_and(|own| (own.0, own.1, own.2) == (at.0, at.1, at.2)));
    let element = NodeRef::<leptos::html::Article>::new();
    Effect::new(move |_| {
        if let Some(element) = element.get() && state.follow.get_untracked() == Some(row) {
            state.follow.set(None);
            let _ = element.focus();
        }
    });
    let entries: Vec<_> = all.iter().map(|group| (group.text.clone(), group.entry.clone())).collect();
    let (by_key, by_list) = (shown.clone(), shown.clone());
    let (steps, options) = (entries.clone(), entries);
    let list = options.clone();
    view! {
        <article class="dna-board-card" node_ref=element tabindex="0" data-board-card=row
            draggable=(!fixed).to_string() style:border-inline-start-color=fill aria-current=move || active.get().to_string()
            on:focus=move |_| session.select_cell(at)
            on:dragstart=move |_| state.dragging.set(Some(row))
            on:dragend=move |_| state.dragging.set(None)
            on:keydown=move |event| {
                let next = match event.key().as_str() {
                    _ if fixed || !event.ctrl_key() => None,
                    "ArrowLeft" => index.checked_sub(1),
                    "ArrowRight" => Some(index + 1),
                    _ => None,
                };
                if let Some((_, entry)) = next.and_then(|next| steps.get(next)) {
                    event.prevent_default();
                    event.stop_propagation();
                    enter(session, state, &by_key, row, column, entry);
                }
            }>
            <h3>{heading.clone()}</h3>
            <dl>{fields}</dl>
            {(!fixed).then(|| view! {
                <select class="dna-board-move" aria-label=format!("Move {heading} to") on:change=move |event| {
                    let chosen = event_target_value(&event).parse::<usize>().ok();
                    if let Some((_, entry)) = chosen.and_then(|chosen| list.get(chosen)) {
                        enter(session, state, &by_list, row, column, entry);
                    }
                }>
                    {options.into_iter().enumerate().map(|(own, (text, _))| view! {
                        <option value=own.to_string() selected=own == index>
                            {if text.is_empty() { "(Blank)".to_owned() } else { text }}
                        </option>
                    }).collect_view()}
                </select>
            })}
        </article>
    }
}

/// Moves a card: one value entered in the row's cell, as one step that Undo takes back.
fn enter(session: Session, state: State, shown: &Shown, row: u32, column: usize, entry: &str) {
    let at = shown.cell(row, column);
    let same = shown.cards.iter().any(|card| card.row == row && card.fields[column].entry == entry);
    if same {
        return;
    }
    state.follow.set(Some(row));
    session.submit(Batch {
        id: String::new(),
        workbook: session.stamp().map(|stamp| stamp.workbook),
        base: Some(shown.model),
        expects: vec![],
        selection_seq: None,
        label: Some(format!("Move card to {}", if entry.is_empty() { "(Blank)" } else { entry })),
        changes: vec![Change::Model(ModelChange::Enter { at, text: entry.to_owned(), over: false })],
    });
}

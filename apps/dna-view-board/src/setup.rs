//! The page that a person sees in a workbook without a board, and when they add another. It says what a board is and
//! when one helps, looks at every list of the workbook, and asks three things: what the cards are, what makes the
//! lanes, and what may be moved. Nothing is made before the person says so.

use crate::model::{self, Axis, Card, Fact, Fit, Hold, Kind, Only, Source, grouped};
use crate::reading::{Reading, format_of};
use crate::sources::{Asked, BUDGET, Locks};
use crate::state::{BOARDS, Fixed, Named, State};
use crate::{edits, figures};
use calc_skin::grid::{Area, Key};
use calc_skin::site::SitePage;
use calc_skin::{Interest, query};
use dna_kit::changes::told;
use dna_kit::{Live, Session};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;

/// The most lists that are looked at before the person chooses.
const LOOKS: usize = 12;
/// The most lists that suit no board and still stand among the others.
const POOR: usize = 3;
/// The most columns offered for the lanes as buttons.
const OFFERED: usize = 5;
/// The most lanes of the picture.
const LANES: usize = 8;

/// A list with what it is worth as a board.
#[derive(Clone, PartialEq)]
struct Look {
    source: Source,
    facts: Vec<Fact>,
    sample: Vec<Card>,
    choices: Vec<Axis>,
    fit: Fit,
}

impl Look {
    /// What makes this list, and where it stands.
    fn told(&self, sheet: Option<String>) -> String {
        let made = self.sample.iter().any(|card| card.fields.iter().any(|field| field.spilled)) && self.sample.iter().all(|card| card.fields.iter().all(|field| field.formula || field.text.is_empty()));
        let what = match self.source.kind {
            Kind::Table => "table",
            _ if made => "made by a formula",
            Kind::Named => "named list",
            Kind::Plain => "typed on the worksheet",
        };
        let rows = model::rows_text(&self.source, &self.facts);
        match sheet { Some(sheet) => format!("{rows}, {what}, on {sheet}"), None => format!("{rows}, {what}") }
    }

    fn worth(&self) -> (&'static str, String) {
        let name = |axis: &Axis| self.source.columns[axis.column].clone();
        match (self.fit, self.choices.first()) {
            (Fit::Steps, Some(axis)) => ("Suits a board", format!("{} says how far each row is.", name(axis))),
            (Fit::Groups, Some(axis)) if axis.month => ("Can be a board", format!("Its rows fall into months of {}.", name(axis))),
            (Fit::Groups, Some(axis)) => ("Can be a board", format!("Its rows fall into groups by {}.", name(axis))),
            (Fit::Poor(why), _) => ("Not much of a board", why.into()),
            _ => ("", String::new()),
        }
    }
}

/// Looks at the lists one after the other. `None` until all of them are read.
fn looks(session: Session, reading: Reading, picked: RwSignal<Option<String>>) -> Memo<Option<Vec<Look>>> {
    let slots: Vec<_> = (0..LOOKS).map(|_| (session.following_with_budget::<query::Cells>(BUDGET), Asked::new(session))).collect();
    Memo::new(move |before: Option<&Option<Vec<Look>>>| {
        let mut lists = reading.lists.get()?.all;
        // One that the person pointed out is looked at, however many there are.
        if let Some(at) = picked.with(|name| name.as_ref().and_then(|name| lists.iter().position(|list| list.name == *name))).filter(|at| *at >= LOOKS) {
            lists.swap(at, LOOKS - 1);
        }
        let mut all = Vec::new();
        let mut waits = false;
        for (index, (cells, facts)) in slots.iter().enumerate() {
            let source = lists.get(index);
            let body = source.and_then(Source::body);
            let top = cells.at(body.map(|Area(first, last)| {
                let right = last.3.min(first.3 + model::COLUMNS as u32 - 1);
                query::Cells { interest: Interest::Area(Area(first, Key(last.0, last.1, last.2.min(first.2 + 2), right))) }
            }));
            let answer = facts.at(source.zip(body).map(|(source, body)| (body.0, model::facts_of(source))));
            let Some(source) = source else { continue };
            let (sample, facts) = match (top, answer) {
                (Live::Ready(top), Live::Ready(answer)) => {
                    let sample = model::cards(source, &top.body.cells);
                    let facts = model::facts(source, &answer, &sample);
                    (sample, facts)
                }
                (Live::Refused(_), _) | (_, Live::Refused(_)) => (Vec::new(), Vec::new()),
                _ => { waits = true; continue }
            };
            let choices = model::choices(source, &facts);
            let fit = if facts.is_empty() { Fit::Poor("Its columns could not be looked at beforehand.") } else { model::fit(source, &facts, &choices) };
            all.push(Look { source: source.clone(), facts, sample, choices, fit });
        }
        if waits {
            return before.cloned().flatten();
        }
        let here = session.active_sheet().map(|sheet| (sheet.0, sheet.1));
        all.sort_by_key(|look| (look.fit, here != Some((look.source.area.0.0, look.source.area.0.1))));
        Some(all)
    })
}

/// The boards that the workbook has, each with its list.
fn boards(session: Session) -> Vec<(String, String)> {
    let names = BOARDS.all(session);
    let Live::Ready(part) = session.view_part() else { return Vec::new() };
    names.into_iter().filter_map(|own| {
        let doc = part.body.documents.iter().find(|doc| doc.id == own.doc)?;
        Some((doc.body.get("list")?.as_str()?.to_owned(), own.name))
    }).collect()
}

fn mark(fit: Fit) -> &'static str {
    match fit { Fit::Steps => "steps", Fit::Groups => "groups", Fit::Poor(_) => "poor" }
}

fn called(source: &Source, axis: Axis) -> String {
    let name = &source.columns[axis.column];
    if axis.month { format!("{name}, by month") } else { name.clone() }
}

pub(crate) fn page(session: Session, state: State, reading: Reading) -> impl IntoView {
    let picked = RwSignal::new(None::<String>);
    let looks = looks(session, reading, picked);
    let column = RwSignal::new(None::<Axis>);
    let moves = RwSignal::new(true);
    // The list that suits best is chosen until the person chooses, so that one press makes its board.
    let chosen = Memo::new(move |_| looks.with(|looks| {
        let looks = looks.as_ref()?;
        picked.with(|name| name.as_ref().and_then(|name| looks.iter().find(|look| look.source.name == *name)))
            .or_else(|| looks.first().filter(|look| !matches!(look.fit, Fit::Poor(_)))).cloned()
    }));
    let axis = Memo::new(move |_| column.get().or_else(|| chosen.with(|look| look.as_ref()?.choices.first().copied())));
    let some = move || looks.with(|looks| looks.as_ref().is_some_and(|looks| !looks.is_empty()));
    let none_fits = move || looks.with(|looks| looks.as_ref().is_some_and(|looks| looks.iter().all(|look| matches!(look.fit, Fit::Poor(_)))));
    let another = move || state.unset.get();
    let writable = edits::writable(session);
    let make = move || if let Some(look) = chosen.get_untracked() {
        let source = look.source;
        state.choose(source.name.clone());
        if let Some(axis) = axis.get_untracked() {
            let lanes = Some(Named { column: source.columns[axis.column].clone(), month: axis.month });
            state.boards.update(|boards| {
                let setting = boards.entry(source.name.clone()).or_default();
                (setting.lanes, setting.fixed) = (lanes, Fixed { cards: !moves.get_untracked(), ..setting.fixed });
            });
        }
        state.keep(session);
        // The button that was pressed goes away with this page, and the board takes the keyboard.
        if let Ok(Some(board)) = document().query_selector("[data-dnacalc=board]") {
            let _ = board.unchecked_into::<leptos::web_sys::HtmlElement>().focus();
        }
    };
    view! {
        <div class="dna-board-start" data-board="start">
            <div class="dna-board-heading">
                <h2>{move || if another() { "Set up another board" } else { "Set up a board" }}</h2>
                {(!state.own).then(|| move || (!state.asks.get()).then(|| dna_kit::kept::switcher(session, BOARDS)))}
            </div>
            <p>"A board shows the rows of a list as cards. The cards stand in lanes, one lane for each value of a column such as Status. \
                When you move a card to another lane, its row in the worksheet gets the new value. It is the same workbook, seen another way."</p>
            <div class="dna-board-when">
                <section><h3>"A board helps with"</h3><ul>
                    <li>"work that goes through steps: tasks, orders, deals, repairs, applicants"</li>
                    <li>"rows that are shared out: by person, by region, by month"</li>
                    <li>"seeing how many there are in each step, and what they add up to"</li>
                </ul></section>
                <section><h3>"It doesn't help with"</h3><ul>
                    <li>"a calculation, such as a budget or a loan. What-if and the Model map are made for those."</li>
                    <li>"a list where no value comes back, such as prices or measurements"</li>
                </ul></section>
            </div>
            <p class="dna-board-aside">
                <a href=SitePage::BoardGuide.url() target="_blank" rel="noopener">"How a board works"</a>" · "
                <a href=SitePage::ViewsGuide.url() target="_blank" rel="noopener">"Which view for what"</a>
            </p>
            {move || (looks.with(Option::is_none) && reading.lists.with(Option::is_some)).then(|| view! { <p role="status" aria-busy="true">"Looking at the lists of this workbook…"</p> })}
            {move || looks.with(|looks| looks.as_ref().is_some_and(Vec::is_empty)).then(|| view! {
                <p data-board="no-list">{move || if reading.lists.with(|lists| lists.as_ref().is_some_and(|lists| !lists.used)) {
                    "This workbook is empty, so start with one of the lists below."
                } else {
                    "This workbook has no list: no row of headers with rows under it. Another view may suit it better. If you do want to keep a list in it, start one below."
                }}</p>
            })}
            {move || some().then(|| view! {
                <section class="dna-board-question" data-board="question-cards">
                    <h3><b>"1"</b>"What are the cards?"</h3>
                    <p>{move || if none_fits() {
                        "These are the lists of this workbook. None of them looks like a good board, and that is fine: another view may suit this workbook better."
                    } else {
                        "These are the lists of this workbook. Each row becomes a card. A list needs headers and rows under them; it needn't be an Excel table."
                    }}</p>
                    {move || {
                        let shown = boards(session);
                        let tiles = |looks: Vec<Look>| looks.into_iter().map(|look| tile(session, look, shown.clone(), chosen, move |name| {
                            picked.set(Some(name));
                            column.set(None);
                        })).collect_view();
                        let (poor, fits): (Vec<_>, Vec<_>) = looks.get().unwrap_or_default().into_iter().partition(|look| matches!(look.fit, Fit::Poor(_)));
                        // A workbook of calculations has many small lists, and they aren't the answer here.
                        let few = poor.len() <= POOR;
                        let count = poor.len();
                        view! {
                            <div role="radiogroup" aria-label="What are the cards?">
                                {(!fits.is_empty()).then(|| view! { <div class="dna-board-looks">{tiles(fits)}</div> })}
                                {if few {
                                    view! { <div class="dna-board-looks">{tiles(poor)}</div> }.into_any()
                                } else {
                                    view! {
                                        <details class="dna-board-point" data-board="poor" open=move || picked.with(Option::is_some)>
                                            <summary>{format!("{count} lists that don't look like a board")}</summary>
                                            <div class="dna-board-looks">{tiles(poor)}</div>
                                        </details>
                                    }.into_any()
                                }}
                            </div>
                        }
                    }}
                    {move || reading.lists.with(|lists| lists.as_ref().map_or(0, |lists| lists.all.len())).checked_sub(LOOKS + 1).map(|more| {
                        view! { <p class="dna-board-aside">{format!("{} more lists can be chosen under List once a board is there.", more + 1)}</p> }
                    })}
                </section>
            })}
            {(!state.own).then(|| move || looks.with(Option::is_some).then(|| point_out(session, state, reading, picked, column)))}
            {move || chosen.get().map(|look| view! {
                {lanes(session, look.clone(), axis, column)}
                {may_move(session, look.clone(), axis, moves)}
                <div class="dna-board-make">
                    <button type="button" class="dna-board-primary" data-board="make" on:click=move |_| make()>
                        {if look.choices.is_empty() { "Choose from its columns" } else { "Make this board" }}</button>
                    <span>{if look.choices.is_empty() {
                        "The next page shows what each column holds."
                    } else if writable {
                        "Your worksheets stay as they are. Everything can be changed later, and a workbook can have several boards, also of the same list."
                    } else {
                        "The workbook is open for reading only, so this board is not kept."
                    }}</span>
                </div>
            })}
            {writable.then(|| view! {
                <section class="dna-board-question">
                    {move || some().then(|| view! { <h3>"Or start a new list"</h3> })}
                    <p>"Each of these is an ordinary Excel table, on an empty worksheet or on a new one, with the lanes as the allowed values of its column."</p>
                    {crate::start::ready(session, state, reading)}
                </section>
            })}
            {move || (some() && !state.asks.get() && !state.unset.get()).then(|| view! {
                <button type="button" class="dna-board-quiet" data-board="back" on:click=move |_| state.back()>"Back to the board"</button>
            })}
        </div>
    }
}

/// A list as a choice, with what it is worth as a board.
fn tile(session: Session, look: Look, boards: Vec<(String, String)>, chosen: Memo<Option<Look>>, pick: impl Fn(String) + 'static) -> impl IntoView {
    let name = look.source.name.clone();
    let at = look.source.area.0;
    let sheet = session.summary().and_then(|book| book.sheets.into_iter().find(|sheet| (sheet.sheet.0, sheet.sheet.1) == (at.0, at.1))).map(|sheet| sheet.name)
        .filter(|sheet| *sheet != name && !name.contains('!'));
    let (worth, why) = look.worth();
    let (own, pressed, list) = (name.clone(), name.clone(), name.clone());
    let shown: Vec<_> = boards.into_iter().filter(|(list, _)| *list == name).map(|(_, board)| board).collect();
    view! {
        <button type="button" role="radio" class="dna-board-look" data-board-list=list data-board-fit=mark(look.fit)
            aria-checked=move || chosen.with(|look| look.as_ref().is_some_and(|look| look.source.name == pressed)).to_string() on:click=move |_| pick(own.clone())>
            <strong>{name}</strong>
            <small>{look.told(sheet)}</small>
            <span><b>{worth}</b>{format!(". {why}")}</span>
            {(!shown.is_empty()).then(|| view! { <small>{format!("Already shown by {}", shown.join(", "))}</small> })}
        </button>
    }
}

/// For a list that was not found: the person says where its headers are.
fn point_out(session: Session, state: State, reading: Reading, picked: RwSignal<Option<String>>, column: RwSignal<Option<Axis>>) -> impl IntoView {
    let field = NodeRef::<leptos::html::Input>::new();
    let add = move || {
        let text = field.get_untracked().map(|field| field.value()).unwrap_or_default();
        told(session, figures::point_out(session, state, reading, &text).map(|name| {
            picked.set(Some(name));
            column.set(None);
        }));
    };
    view! {
        <details class="dna-board-point">
            <summary>"A list is missing?"</summary>
            <form on:submit=move |event| { event.prevent_default(); add(); }>
                <label>"Where its headers are "<input type="text" node_ref=field data-board="headers" placeholder="Sheet1!B4:F4" spellcheck="false" autocomplete="off" on:keydown=|event| event.stop_propagation() /></label>
                <button type="submit" data-board="use-headers">"Look there"</button>
                <p>"The list is everything under those cells, down to the first empty row. The cells can be typed or come from one formula or several."</p>
            </form>
        </details>
    }
}

/// What makes the lanes, with a picture of them from the list as it is.
fn lanes(session: Session, look: Look, axis: Memo<Option<Axis>>, column: RwSignal<Option<Axis>>) -> Option<impl IntoView> {
    if look.choices.is_empty() {
        return None;
    }
    let source = look.source.clone();
    let offered: Vec<Axis> = look.choices.iter().copied().take(OFFERED).collect();
    let others: Vec<(String, Axis)> = look.facts.iter().enumerate()
        .filter(|(at, fact)| !offered.iter().any(|axis| axis.column == *at) && (fact.date || fact.lanes()))
        .map(|(at, fact)| Axis { column: at, month: fact.date }).map(|axis| (called(&source, axis), axis)).collect();
    let other = { let offered = offered.clone(); move || axis.get().is_some_and(|axis| !offered.contains(&axis)) };
    let buttons = offered.iter().map(|own| {
        let own = *own;
        let name = called(&source, own);
        view! {
            <button type="button" role="radio" data-board-by=name.clone() aria-checked=move || (axis.get() == Some(own)).to_string() on:click=move |_| column.set(Some(own))>{name.clone()}</button>
        }
    }).collect_view();
    let choices = others.clone();
    Some(view! {
        <section class="dna-board-question" data-board="question-lanes">
            <h3><b>"2"</b>"What makes the lanes?"</h3>
            <p>"Each value of this column becomes a lane. You can have a board by another column too: make one, then add a board."</p>
            <div class="dna-board-by" role="radiogroup" aria-label="What makes the lanes?">
                {buttons}
                {(!others.is_empty()).then(|| view! {
                    <select data-board="by-other" aria-label="Another column" on:change=move |event| {
                        let text = event_target_value(&event);
                        column.set(choices.iter().find(|(name, _)| *name == text).map(|(_, axis)| *axis));
                    }>
                        <option value="" prop:selected=move || !other()>"Another column"</option>
                        {others.into_iter().map(|(name, own)| view! { <option value=name.clone() prop:selected=move || axis.get() == Some(own)>{name.clone()}</option> }).collect_view()}
                    </select>
                })}
            </div>
            {picture(session, look, axis)}
        </section>
    })
}

/// The lanes with their numbers of rows, and the first row as a card in its lane.
fn picture(session: Session, look: Look, axis: Memo<Option<Axis>>) -> impl IntoView {
    let (formats, entries, asked) = (session.following::<query::CellFormatFor>(), session.following_with_budget::<query::ColumnEntries>(BUDGET), Asked::new(session));
    let (source, facts) = (look.source.clone(), look.facts.clone());
    let groups = Memo::new(move |before: Option<&(Option<Axis>, Vec<model::Group>)>| {
        let own = axis.get();
        let first = own.zip(source.body()).map(|(axis, body)| source.cell(body.0.2, axis.column));
        let format = format_of(formats, first);
        let allowed = entries.at(first.map(|at| query::ColumnEntries { at, use_validation: true }));
        let only = Only { written: !facts.is_empty() && facts.iter().all(|fact| fact.blanks > 0), ..Only::default() };
        let answer = asked.at(own.zip(first).zip(format).map(|((axis, at), format)| (at, model::counts(&source, axis, &only, &format))));
        let Live::Ready(answer) = answer else { return before.filter(|(held, _)| *held == own).cloned().unwrap_or((own, Vec::new())) };
        let known: Vec<String> = match allowed {
            Live::Ready(answer) if answer.body.validation && own.is_some_and(|axis| !axis.month) => {
                answer.body.entries.iter().filter(|value| **value != calc_skin::RawValue::Blank).map(calc_skin::RawValue::display).collect()
            }
            _ => Vec::new(),
        };
        (own, model::arranged(&model::counted(&answer), &known, usize::MAX, false).0)
    });
    let sample = look.sample.into_iter().next();
    let (facts, columns) = (look.facts, look.source.columns);
    move || {
        let (own, all) = groups.get();
        let own = own?;
        let more = all.len().saturating_sub(LANES);
        let first = sample.as_ref().map(|card| {
            let title = model::title(&facts, &[own.column]);
            let fields: Vec<_> = model::fields(&facts, &[own.column, title]).into_iter().take(2).filter(|field| !card.fields[*field].text.is_empty())
                .map(|field| (columns[field].clone(), card.fields[field].text.clone())).collect();
            (card.fields[own.column].text.clone(), card.fields[title].text.clone(), fields)
        });
        Some(view! {
            <div class="dna-board-preview" data-board="preview" role="img" aria-label="The board as it will be">
                {all.into_iter().take(LANES).map(|group| {
                    let card = first.clone().filter(|(value, ..)| !own.month && model::same(value, &group.text)).map(|(_, title, fields)| view! {
                        <p><strong>{title}</strong>{fields.into_iter().map(|(name, text)| view! { <small>{format!("{name} {text}")}</small> }).collect_view()}</p>
                    });
                    let bare = group.count.min(3).saturating_sub(u32::from(card.is_some()));
                    view! {
                        <div data-board-preview=group.text.clone()><header><strong>{edits::called(&group.text).to_owned()}</strong><span>{grouped(group.count)}</span></header>
                            {card}{(0..bare).map(|_| view! { <i></i> }).collect_view()}</div>
                    }
                }).collect_view()}
                {(more > 0).then(|| view! { <div><header><strong>{format!("{more} more")}</strong></header></div> })}
            </div>
        })
    }
}

/// Whether the cards can be moved, and why not where they can't.
fn may_move(session: Session, look: Look, axis: Memo<Option<Axis>>, moves: RwSignal<bool>) -> Option<impl IntoView> {
    if look.choices.is_empty() {
        return None;
    }
    let locks = Locks::new(session);
    let (source, facts, sample) = (look.source, look.facts, look.sample);
    let writable = edits::writable(session);
    let said = Memo::new(move |_| {
        let axis = axis.get()?;
        let column = axis.column;
        let cells = source.body().map(|body| Area(source.cell(body.0.2, column), source.cell(body.1.2, column)));
        let locked = locks.hold(cells);
        let made = source.kind != Kind::Table && sample.iter().any(|card| card.fields.iter().any(|field| field.spilled)) && sample.iter().all(|card| card.fields.iter().all(|field| field.formula || field.text.is_empty()));
        let hold = if !writable {
            Some(Hold::Reading)
        } else if axis.month {
            Some(Hold::Month)
        } else if made {
            Some(Hold::Spilled)
        } else if facts[column].formula || source.calculated.get(column).copied().unwrap_or(false) {
            Some(Hold::Formula)
        } else {
            locked.then_some(Hold::Locked)
        };
        Some((hold.is_none(), hold.map_or_else(|| format!("A card that you drag to another lane enters that lane's value under {} in its row.", source.columns[column]), |hold| hold.told(&source, column))))
    });
    Some(view! {
        <section class="dna-board-question" data-board="question-moves">
            <h3><b>"3"</b>"Can cards be moved?"</h3>
            {move || said.get().map(|(can, text)| view! {
                {can.then(|| view! {
                    <label class="dna-board-check"><input type="checkbox" data-board="can-move" prop:checked=move || moves.get()
                        on:change=move |event| moves.set(event_target_checked(&event)) />"Cards can be moved"</label>
                })}
                <p data-board="moves">{text}</p>
            })}
        </section>
    })
}


//! What else the workbook knows about the cards and lanes of a board: lists with a row for each lane, and lists whose
//! rows belong to a card. They are found by what the cells hold. A list belongs to this one when a column of it repeats
//! the values of a column here that tells the rows apart, such as Hours[Job] and Jobs[Job].

use crate::model::{self, Axis, Card, Kind, Source, constant};
use crate::sources::{Asked, BUDGET, Locks};
use crate::edits;
use calc_skin::grid::{Area, Key};
use calc_skin::{Change, Interest, ModelChange, RawValue, query};
use dna_kit::changes::{enter, submit, told};
use dna_kit::{Live, Session};
use leptos::prelude::*;

/// The most other lists, and the most of their columns, that are looked at.
const LISTS: usize = 12;
const COLUMNS: usize = 12;
/// The most rows of a list with a row for each lane.
const LANE_ROWS: u32 = 200;
/// How many rows of a card the Row panel shows.
const ROWS: usize = 20;

/// Another list, with the column that says which row of this one it is about.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Link {
    pub list: Source,
    pub column: usize,
    /// The column of this list with the same values.
    pub own: usize,
}

fn others(all: &[Source], own: &Source) -> Vec<Source> {
    let (one, other) = (|area: Area| (area.0.0, area.0.1), own.area);
    let apart = |area: Area| one(area) != one(other) || area.1.2 < other.0.2 || other.1.2 < area.0.2 || area.1.3 < other.0.3 || other.1.3 < area.0.3;
    all.iter().filter(|list| list.name != own.name && apart(list.area)).take(LISTS).cloned().collect()
}

/// The lists with one row for each lane, with the column that names the lane. `lanes` are the values, as a formula
/// writes them.
pub(crate) fn of_lanes(session: Session, lists: Memo<Vec<Source>>, own: Memo<Option<(Source, Vec<String>)>>) -> Memo<Vec<(Source, usize)>> {
    let asked = Asked::new(session);
    Memo::new(move |before: Option<&Vec<(Source, usize)>>| {
        let found = own.get().filter(|(_, lanes)| lanes.len() > 1).map(|(source, lanes)| {
            let pairs: Vec<(Source, usize)> = lists.with(|all| others(all, &source)).into_iter().filter(|list| list.rows() <= LANE_ROWS)
                .flat_map(|list| (0..list.columns.len().min(4)).map(move |column| (list.clone(), column))).collect();
            let tests = pairs.iter().map(|(list, column)| {
                let cells = list.reads(*column);
                format!("IFERROR((SUM(--ISNUMBER(XMATCH({{{}}},{cells})))={})*(ROWS(UNIQUE({cells}))=ROWS({cells})),0)", lanes.join(";"), lanes.len())
            }).collect::<Vec<_>>().join(",");
            (source.area.0, pairs, format!("=HSTACK({tests})"))
        }).filter(|(_, pairs, _)| !pairs.is_empty());
        let answer = asked.at(found.as_ref().map(|(at, _, formula)| (*at, formula.clone())));
        let Some((_, pairs, _)) = found else { return Vec::new() };
        match answer {
            Live::Ready(answer) => {
                let mut kept: Vec<(Source, usize)> = Vec::new();
                for (pair, held) in pairs.into_iter().zip(model::values(&answer)) {
                    if held == "1" && !kept.iter().any(|(list, _)| list.name == pair.0.name) {
                        kept.push(pair);
                    }
                }
                kept
            }
            Live::Loading => before.cloned().unwrap_or_default(),
            _ => Vec::new(),
        }
    })
}

/// The lists whose rows belong to rows of this one, each with the column that says to which.
pub(crate) fn of_rows(session: Session, lists: Memo<Vec<Source>>, own: Memo<Option<Source>>) -> Memo<Vec<Link>> {
    let asked = Asked::new(session);
    Memo::new(move |before: Option<&Vec<Link>>| {
        let found = own.get().map(|source| {
            let mut pairs: Vec<Link> = Vec::new();
            for list in lists.with(|all| others(all, &source)) {
                let wide = list.columns.len().min(COLUMNS);
                // A column with the same name is the one. Otherwise the texts say it.
                let named: Vec<_> = (0..wide).filter_map(|column| Some((column, source.column(&list.columns[column]).filter(|own| *own < COLUMNS)?))).collect();
                let all = if named.is_empty() {
                    (0..wide.min(4)).flat_map(|column| (0..source.columns.len().min(3)).map(move |own| (column, own))).collect()
                } else {
                    named
                };
                pairs.extend(all.into_iter().map(|(column, own)| Link { list: list.clone(), column, own }));
            }
            // How much of the other column is found here: nothing where this column doesn't tell the rows apart.
            let tests = pairs.iter().map(|link| {
                let (theirs, own) = (link.list.reads(link.column), source.reads(link.own));
                let named = link.list.columns[link.column].eq_ignore_ascii_case(&source.columns[link.own]);
                let share = format!("LET(u,UNIQUE({theirs}),t,IFERROR(u<>\"\",FALSE),SUM(t*ISNUMBER(XMATCH(u,{own})))/MAX(1,SUM(--t)))");
                let fits = if named { format!("({share}>=0.5)+(COUNTA({theirs})=0)>0") } else { format!("AND(COUNT({theirs})=0,SUM(--({theirs}<>\"\"))>1,{share}>=0.8)") };
                format!("IFERROR(({fits})*(ROWS(UNIQUE({own}))=ROWS({own})),0)")
            }).collect::<Vec<_>>().join(",");
            (source.area.0, pairs, format!("=HSTACK({tests})"))
        }).filter(|(_, pairs, _)| !pairs.is_empty());
        let answer = asked.at(found.as_ref().map(|(at, _, formula)| (*at, formula.clone())));
        let Some((_, pairs, _)) = found else { return Vec::new() };
        match answer {
            Live::Ready(answer) => {
                let mut kept: Vec<Link> = Vec::new();
                for (link, held) in pairs.into_iter().zip(model::values(&answer)) {
                    if held == "1" && !kept.iter().any(|own| own.list.name == link.list.name) {
                        kept.push(link);
                    }
                }
                kept
            }
            Live::Loading => before.cloned().unwrap_or_default(),
            _ => Vec::new(),
        }
    })
}

/// A value of the card's own row, as a figure writes it.
pub(crate) fn own_value(source: &Source, column: usize) -> String {
    let name = &source.columns[column];
    let escaped: String = name.chars().flat_map(|letter| matches!(letter, '[' | ']' | '#' | '\'' | '@').then_some('\'').into_iter().chain([letter])).collect();
    if name.chars().all(char::is_alphanumeric) { format!("[@{name}]") } else { format!("[@[{escaped}]]") }
}

/// A figure for a card from the rows that belong to it: their number, or the sum of a column.
pub(crate) fn figure(source: &Source, link: &Link, sum: Option<usize>) -> (String, String) {
    let (theirs, own) = (link.list.reads(link.column), own_value(source, link.own));
    let label = sum.map_or_else(|| link.list.name.clone(), |column| link.list.columns[column].clone());
    // SUMIFS and COUNTIFS would read a value with * or ? in it as a pattern, and "007" as the number 7. The rows are the
    // ones that the Row panel shows, also where a cell there holds an error.
    let same = format!("IFERROR({theirs}={own},FALSE)");
    let formula = match sum.map(|column| link.list.reads(column)) {
        Some(sum) => format!("=SUM(FILTER({sum},{same},0))"),
        None => format!("=SUM(--{same})"),
    };
    (label, formula)
}

/// A figure for a lane or a row across: a column of the list that has a row for each.
pub(crate) fn lane_figure(list: &Source, key: usize, column: usize, name: &str) -> (String, String) {
    (list.columns[column].clone(), format!("=XLOOKUP({name},{},{},\"\")", list.reads(key), list.reads(column)))
}

/// The columns of each of these lists that can be added up, from their first rows.
pub(crate) fn numbers(session: Session, links: Memo<Vec<Link>>) -> Memo<Vec<(Link, Vec<usize>)>> {
    let cells = session.following_with_budget::<query::Cells>(BUDGET);
    Memo::new(move |_| {
        let links = links.get();
        let areas: Vec<Area> = links.iter().filter_map(|link| {
            let Area(first, last) = link.list.body()?;
            Some(Area(first, Key(last.0, last.1, last.2.min(first.2 + 2), last.3.min(first.3 + model::COLUMNS as u32 - 1))))
        }).collect();
        let none = areas.is_empty();
        let held = match cells.at((!none).then_some(query::Cells { interest: Interest::Areas(areas) })) { Live::Ready(answer) => answer.body.cells, _ => Vec::new() };
        links.into_iter().map(|link| {
            let first = link.list.area.0;
            let own: Vec<_> = held.iter().filter(|cell| link.list.body().is_some_and(|body| model::within(body, cell.at))).collect();
            let adds = (0..link.list.columns.len().min(model::COLUMNS)).filter(|column| {
                let here: Vec<_> = own.iter().filter(|cell| cell.at.3 == first.3 + *column as u32 && !cell.text.is_empty()).collect();
                *column != link.column && !here.is_empty() && here.iter().all(|cell| matches!(cell.shown.value, calc_skin::RawValue::Number { .. }) && !cell.entered_date)
            }).collect();
            (link, adds)
        }).collect()
    })
}

/// What the Row panel shows of the other lists: the rows that belong to the row in the panel, and a way to add one.
pub(crate) fn rows(session: Session, place: Memo<Option<(Source, u32)>>, lists: Memo<Vec<Source>>) -> impl IntoView {
    let links = of_rows(session, lists, Memo::new(move |_| place.with(|place| place.as_ref().map(|(source, _)| source.clone()))));
    let count = Memo::new(move |_| links.with(Vec::len));
    move || (0..count.get()).map(|index| {
        let link = Memo::new(move |_| links.with(|links| links.get(index).cloned()));
        belonging(session, place, link)
    }).collect_view()
}

/// Where a person came from when they went to a row of another list.
#[derive(Clone, Copy, Default)]
pub(crate) struct From(pub RwSignal<Option<(Key, String, String)>>);

fn belonging(session: Session, place: Memo<Option<(Source, u32)>>, link: Memo<Option<Link>>) -> impl IntoView {
    let (asked, cells, under) = (Asked::new(session), session.following_with_budget::<query::Cells>(BUDGET), session.following_with_budget::<query::Cells>(BUDGET));
    let key = session.following_with_budget::<query::Cells>(BUDGET);
    let found = Memo::new(move |before: Option<&Option<(Key, u32, Vec<Card>)>>| {
        let held = place.get().zip(link.get()).and_then(|((source, row), link)| {
            let first = source.body()?.0.2;
            let at = source.cell(row, link.own);
            let formula = format!(
                "=LET(k,IFERROR({}=INDEX({},{}),FALSE),n,SUM(--k),n&\"|\"&IF(n=0,\"\",TEXTJOIN(\",\",TRUE,TAKE(FILTER(SEQUENCE(ROWS(k)),k),-{ROWS}))))",
                link.list.reads(link.column), source.reads(link.own), row - first + 1,
            );
            Some((at, link, formula))
        });
        let answer = asked.at(held.as_ref().map(|(at, _, formula)| (*at, formula.clone())));
        let ready = match (&held, answer) {
            (Some((at, link, _)), Live::Ready(answer)) => {
                let text = model::values(&answer).into_iter().next().unwrap_or_default();
                let (count, rows) = text.split_once('|').unwrap_or(("0", ""));
                let top = link.list.body().map_or(0, |body| body.0.2);
                let rows: Vec<u32> = rows.split(',').filter_map(|row| Some(top + row.parse::<u32>().ok()? - 1)).collect();
                Some((*at, count.parse::<u32>().unwrap_or(0), rows, link.list.clone()))
            }
            _ => None,
        };
        let areas = ready.as_ref().map(|(_, _, rows, list)| {
            let last = list.columns.len().min(model::COLUMNS) - 1;
            rows.iter().map(|row| Area(list.cell(*row, 0), list.cell(*row, last))).collect::<Vec<_>>()
        }).filter(|areas| !areas.is_empty());
        let none = areas.is_none();
        let read = cells.at(areas.map(|areas| query::Cells { interest: Interest::Areas(areas) }));
        held?;
        let Some((at, count, _, list)) = ready else { return before.cloned().flatten().filter(|(own, ..)| held_same(*own, place, link)) };
        match read {
            Live::Ready(answer) => Some((at, count, model::cards(&list, &answer.body.cells))),
            _ if none => Some((at, count, Vec::new())),
            _ => before.cloned().flatten().filter(|(own, ..)| *own == at),
        }
    });
    // What stands under the other list decides where its next row goes, and the value of this row names it.
    let room = Memo::new(move |_| {
        let (list, body) = link.with(|link| link.as_ref().and_then(|link| Some((link.list.clone(), link.list.body()?))))?;
        let Live::Ready(answer) = under.at(Some(query::Cells { interest: Interest::Area(Area(Key(body.0.0, body.0.1, body.1.2, body.0.3), Key(body.1.0, body.1.1, body.1.2 + 2, body.1.3))) })) else { return None };
        let filled = |row: u32| answer.body.cells.iter().any(|cell| cell.at.2 == row && !cell.input.is_empty());
        let free = (list.rows() == 1 && !filled(body.1.2)).then_some(body.1.2);
        Some((free, filled(body.1.2 + if list.kind == Kind::Plain { 2 } else { 1 })))
    });
    let entry = Memo::new(move |_| {
        let at = place.get().zip(link.get()).map(|((source, row), link)| source.cell(row, link.own));
        match key.at(at.map(|at| query::Cells { interest: Interest::Area(Area(at, at)) })) {
            // What a formula gives goes in as the value that it is: the text "007" typed again would be the number 7.
            Live::Ready(answer) => answer.body.cells.first().map(|cell| {
                let value = cell.input.starts_with('=').then(|| cell.shown.value.clone()).filter(|value| !matches!(value, RawValue::Other { .. } | RawValue::Blank));
                (cell.text.clone(), value.ok_or_else(|| cell.input.clone()))
            }),
            _ => None,
        }
    });
    let name = move || entry.get().map(|(text, _)| text).unwrap_or_default();
    let locks = Locks::new(session);
    let open = Memo::new(move |_| {
        let Some(link) = link.get() else { return false };
        let made = found.with(|found| found.as_ref().is_some_and(|(_, _, rows)| !rows.is_empty() && rows.iter().all(|card| card.fields[link.column].formula)));
        edits::writable(session) && room.with(Option::is_some) && link.list.kind != Kind::Named && !made && !locks.hold(link.list.body()) && entry.with(|entry| entry.as_ref().is_some_and(|(text, _)| !text.is_empty()))
    });
    let go = move |to: Key| {
        if let Some((source, row)) = place.get_untracked() && let Some(link) = link.get_untracked() {
            session.local::<From>().0.set(Some((source.cell(row, link.own), untrack(name), source.name)));
        }
        session.navigate_cell(to);
    };
    let add = move || {
        let (Some(link), Some((_, entry)), Some((free, blocked))) = (link.get_untracked(), entry.get_untracked(), room.get_untracked()) else { return };
        let done = edits::row_under(&link.list, free, blocked).and_then(|(row, changes)| {
            let mut changes: Vec<Change> = changes.into_iter().map(Change::Model).collect();
            let at = link.list.cell(row, link.column);
            changes.push(match entry {
                Ok(value) => Change::Model(ModelChange::EnterLiteral { at, areas: vec![Area(at, at)], value }),
                Err(typed) => enter(at, typed),
            });
            let to = link.list.cell(row, usize::from(link.column == 0 && link.list.columns.len() > 1));
            submit(session, &format!("Add to {}", link.list.name), changes, move || go(to))
        });
        told(session, done);
    };
    #[cfg(test)]
    visited::capture(open, name, add, found);
    move || link.get().map(|link| {
        let columns: Vec<usize> = (0..link.list.columns.len().min(model::COLUMNS)).filter(|column| *column != link.column).take(3).collect();
        let heads = columns.iter().map(|column| view! { <th>{link.list.columns[*column].clone()}</th> }).collect_view();
        let (list, title, mark) = (link.list.clone(), link.list.name.clone(), link.list.name.clone());
        view! {
            <section class="dna-row-belongs" data-row-list=mark>
                <header><strong>{title}</strong><span>{move || found.with(|found| found.as_ref().map(|(_, count, _)| model::grouped(*count)))}</span></header>
                {move || found.with(|found| found.as_ref().filter(|(_, count, _)| *count > 0).map(|(_, count, rows)| {
                    let more = *count as usize > rows.len();
                    view! {
                        <table><thead><tr>{heads.clone()}</tr></thead><tbody>
                            {rows.iter().map(|card| {
                                let to = list.cell(card.row, columns[0]);
                                view! { <tr data-row-of=card.row on:click=move |_| go(to)>{columns.iter().enumerate().map(|(at, column)| {
                                    let text = card.fields[*column].text.clone();
                                    if at == 0 { view! { <td><button type="button" title="Show this row">{if text.is_empty() { "(Blank)".to_owned() } else { text }}</button></td> }.into_any() } else { view! { <td>{text}</td> }.into_any() }
                                }).collect_view()}</tr> }
                            }).collect_view()}
                        </tbody></table>
                        {more.then(|| view! { <small>{format!("The last {ROWS} of {}", model::grouped(*count))}</small> })}
                    }
                }))}
                {move || open.get().then(|| view! { <button type="button" data-row="add-belonging" on:click=move |_| add()>{move || format!("Add one for {}", name())}</button> })}
            </section>
        }
    })
}

fn held_same(at: Key, place: Memo<Option<(Source, u32)>>, link: Memo<Option<Link>>) -> bool {
    place.with(|place| link.with(|link| place.as_ref().zip(link.as_ref()).is_some_and(|((source, row), link)| source.cell(*row, link.own) == at)))
}

/// The lists that the board knows, for the menus.
pub(crate) fn known(reading: crate::reading::Reading) -> Memo<Vec<Source>> {
    Memo::new(move |_| reading.lists.with(|lists| lists.as_ref().map(|lists| lists.all.clone()).unwrap_or_default()))
}

/// The values of the lanes, or of the rows across, as a formula writes them.
pub(crate) fn groups(reading: crate::reading::Reading, across: bool) -> Memo<Option<(Source, Vec<String>)>> {
    Memo::new(move |_| reading.drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        let axis: Axis = if across { drawn.plan.bands? } else { drawn.plan.lanes };
        let groups = if across { &drawn.bands } else { &drawn.lanes };
        let values = groups.iter().filter(|group| group.open() && !group.text.is_empty() && group.count > 0).map(|group| constant(&group.entry)).collect();
        (!axis.month).then(|| (drawn.source.clone(), values))
    }))
}

#[cfg(test)]
#[path = "reviewed_visits.rs"]
mod visited;

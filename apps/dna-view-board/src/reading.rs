//! What the board is drawn from: each answer of the engine leads to the next question. An answer stays on the
//! screen until the one after it is there.

use crate::model::{self, Ask, Axis, Card, Fact, Group, Hold, Kind, Only, Place, Source};
use crate::sources::{Asked, BUDGET, Lists, Locks, lists};
use crate::state::{Fixed, Named, Setting, State};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Interest, query};
use dna_kit::{Following, Live, Session};
use leptos::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

/// A list with more rows than this is not looked at again for each change of a cell.
const LONG: u32 = 2_000;
/// The most lanes when all of them are asked for.
const EVERY: usize = 60;

/// The chosen list with what is known about its columns.
#[derive(Clone, PartialEq)]
pub(crate) struct Read {
    pub source: Source,
    pub facts: Vec<Fact>,
    /// Its first rows.
    pub sample: Vec<Card>,
    /// Something stands in the row under it.
    pub blocked: bool,
}

/// How the list is drawn, with every choice made.
#[derive(Clone, PartialEq)]
pub(crate) struct Plan {
    pub lanes: Axis,
    pub bands: Option<Axis>,
    pub total: Option<usize>,
    pub title: usize,
    pub fields: Vec<usize>,
    pub hide_empty: bool,
    pub added: Vec<String>,
    pub fixed: Fixed,
}

/// The board as it is drawn.
#[derive(Clone, PartialEq)]
pub(crate) struct Drawn {
    pub source: Source,
    pub plan: Plan,
    pub lanes: Vec<Group>,
    /// The values that stand together in one lane after the others.
    pub other: Vec<Group>,
    pub bands: Vec<Group>,
    pub other_bands: Vec<Group>,
    pub places: Vec<Vec<Place>>,
    /// All bands of each lane, and all lanes of each band, for a board that has bands.
    pub lane_sums: Vec<Place>,
    pub band_sums: Vec<Place>,
    pub cards: BTreeMap<u32, Card>,
    /// A row with nothing in it, that the first card of a new table goes in.
    pub free: Option<u32>,
    pub blocked: bool,
    /// Whether the worksheet's protection keeps the values of the lanes and of the bands.
    pub locked: [bool; 2],
}

impl Drawn {
    /// The rows that the search and the chosen value leave.
    pub(crate) fn rows(&self) -> u32 {
        self.places.iter().flatten().map(|place| place.count).sum()
    }

    pub(crate) fn formula(&self, axis: Axis) -> bool {
        let held = |card: &Card| card.fields[axis.column].formula;
        axis.month || match self.source.kind {
            Kind::Named => self.cards.values().any(held),
            // A formula in one row says nothing of the others.
            Kind::Table | Kind::Plain => self.source.calculated.get(axis.column).copied().unwrap_or(false) || !self.cards.is_empty() && self.cards.values().all(held),
        }
    }

    /// Whether a formula makes all there is of the cards, so that nothing of them can be typed.
    pub(crate) fn spilled(&self) -> bool {
        self.source.kind != Kind::Table && !self.cards.is_empty()
            && self.cards.values().all(|card| card.fields.iter().all(|field| field.formula || field.text.is_empty()))
    }

    /// Why no card can be given another value here, apart from what the workbook allows.
    pub(crate) fn hold(&self, axis: Axis) -> Option<Hold> {
        let at = usize::from(axis != self.plan.lanes);
        if self.plan.fixed.cards {
            Some(Hold::Off)
        } else if axis.month {
            Some(Hold::Month)
        } else if self.spilled() && self.cards.values().any(|card| card.fields.iter().any(|field| field.spilled)) {
            Some(Hold::Spilled)
        } else if self.formula(axis) {
            Some(Hold::Formula)
        } else {
            self.locked[at].then_some(Hold::Locked)
        }
    }

    /// The lane and the band that a row stands in, by their places.
    pub(crate) fn spot(&self, row: u32) -> Option<(usize, usize)> {
        self.places.iter().enumerate().find_map(|(lane, bands)| Some((lane, bands.iter().position(|place| place.rows.contains(&row))?)))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Reading {
    pub lists: Memo<Option<Lists>>,
    /// The list of this board when the workbook has it no more, or has no rows in it.
    pub gone: Memo<Option<String>>,
    pub read: Memo<Option<Read>>,
    pub plan: Memo<Option<Plan>>,
    pub drawn: Memo<Option<Drawn>>,
    /// Why the engine gave no answer.
    pub refused: Memo<Option<String>>,
}

/// The number format of a cell, once it is known.
pub(crate) fn format_of(formats: Following<query::CellFormatFor>, at: Option<Key>) -> Option<String> {
    match formats.at(at.map(|at| query::CellFormatFor { areas: vec![Area(at, at)], active: at })) {
        Live::Ready(facts) => Some(facts.body.common.number_format.unwrap_or_else(|| "General".into())),
        _ => None,
    }
}

/// The values of one axis: counted by the engine, after those that its column allows. A value that was seen stays
/// when its last card leaves.
fn groups(session: Session, state: State, read: Memo<Option<Read>>, axis: Memo<Option<(Source, Axis, Vec<String>)>>) -> Memo<Option<(Vec<Group>, Vec<String>)>> {
    let formats = session.following::<query::CellFormatFor>();
    let choices = session.following_with_budget::<query::ColumnEntries>(BUDGET);
    let asked = Asked::new(session);
    type Key3 = (String, usize, bool);
    let seen = StoredValue::new(None::<(Key3, Vec<Group>)>);
    let _ = state;
    Memo::new(move |before: Option<&Option<(Vec<Group>, Vec<String>)>>| {
        let axis = axis.get();
        let first = axis.as_ref().and_then(|(source, axis, _)| Some(source.cell(source.body()?.0.2, axis.column)));
        let format = format_of(formats, first);
        let allowed = choices.at(first.map(|at| query::ColumnEntries { at, use_validation: true }));
        let written = read.with(|read| read.as_ref().is_some_and(|read| written(&read.facts)));
        let formula = axis.as_ref().zip(first).zip(format.as_ref())
            .map(|(((source, axis, _), at), format)| (at, model::counts(source, *axis, &Only { written, ..Only::default() }, format)));
        let counted = asked.at(formula);
        let (source, axis, added) = axis?;
        let key = (source.name.clone(), axis.column, axis.month);
        let same = seen.with_value(|seen| seen.as_ref().is_some_and(|(own, _)| *own == key));
        let Live::Ready(counted) = counted else { return if same { before.cloned().flatten() } else { None } };
        let mut known = match allowed {
            Live::Ready(answer) if answer.body.validation && !axis.month => answer.body.entries.iter().filter(|value| **value != calc_skin::RawValue::Blank).map(calc_skin::RawValue::display).collect(),
            _ => Vec::new(),
        };
        known.extend(added);
        let now = model::counted(&counted);
        let mut all: Vec<Group> = if same { seen.with_value(|seen| seen.as_ref().map(|(_, seen)| seen.clone())).unwrap_or_default() } else { Vec::new() };
        for group in &mut all {
            group.count = now.iter().find(|own| own.is(group)).map_or(0, |own| own.count);
        }
        let new: Vec<_> = now.into_iter().filter(|own| !all.iter().any(|group| own.is(group))).collect();
        all.extend(new);
        // An empty cell is no step that waits for its next card.
        all.retain(|group| group.count > 0 || !group.text.is_empty());
        seen.set_value(Some((key, all.clone())));
        Some((all, known))
    })
}

/// Whether a row of the list can have nothing in it.
fn written(facts: &[Fact]) -> bool {
    !facts.is_empty() && facts.iter().all(|fact| fact.blanks > 0)
}

fn plan(read: &Read, setting: &Setting, settled: Option<&Named>) -> Option<Plan> {
    let (source, facts) = (&read.source, &read.facts);
    let usable = |axis: &Axis| facts.get(axis.column).is_some_and(|fact| if axis.month { fact.date } else { fact.different <= model::VALUES });
    // The column that was proposed first stays: when the last card leaves a lane, another column could look better.
    let lanes = setting.lanes.as_ref().and_then(|named| named.axis(source)).filter(usable)
        .or_else(|| settled?.axis(source).filter(usable))
        .or_else(|| Some(Axis { column: model::suggested(source, facts)?, month: false }))?;
    let bands = setting.bands.as_ref().and_then(|named| named.axis(source)).filter(usable).filter(|axis| axis.column != lanes.column);
    let named = |name: &String| source.column(name).filter(|column| *column < facts.len());
    let taken: Vec<usize> = [Some(lanes), bands].into_iter().flatten().map(|axis| axis.column).collect();
    let title = setting.title.as_ref().and_then(named).unwrap_or_else(|| model::title(facts, &taken));
    Some(Plan {
        lanes,
        bands,
        total: setting.total.as_ref().and_then(named),
        title,
        fields: match &setting.fields {
            Some(fields) => fields.iter().filter_map(named).filter(|column| *column != title).collect(),
            None => model::fields(facts, &[&taken[..], &[title]].concat()),
        },
        hide_empty: setting.hide_empty,
        added: setting.added.clone(),
        fixed: setting.fixed,
    })
}

pub(crate) fn follow(session: Session, state: State) -> Reading {
    let lists = lists(session);
    // A board stays with its list, also while that has no rows.
    let gone = Memo::new(move |_| {
        let chosen = state.list.get().filter(|name| !name.is_empty() && state.source.with(|source| source.as_ref() == Some(name)))?;
        lists.with(|lists| lists.as_ref().is_some_and(|lists| !lists.all.iter().any(|list| list.name.eq_ignore_ascii_case(&chosen)))).then_some(chosen)
    });
    // The chosen list, else the one on the active sheet, else the first.
    let source = Memo::new(move |_| {
        if state.asks.get() {
            return None;
        }
        let lists = lists.get()?.all;
        let sheet = session.active_sheet();
        let chosen = state.source.get();
        if chosen.as_deref() == Some("") || gone.with(Option::is_some) {
            return None;
        }
        lists.iter().find(|list| chosen.as_ref().is_some_and(|name| name.eq_ignore_ascii_case(&list.name)))
            .or_else(|| lists.iter().find(|list| sheet == Some(Sheet(list.area.0.0, list.area.0.1))))
            .or_else(|| lists.first())
            .cloned()
    });
    Effect::new(move |_| if let Some(lists) = lists.get() {
        state.firsts.set(lists.all.iter().filter_map(|list| Some((list.name.clone(), list.body()?.0))).collect());
        state.places.set(lists.all.iter().filter_map(|list| Some((list.name.clone(), list.place()?))).collect());
        state.known.set(lists.known);
    });
    // The list stays the one it is while the person goes over its cards or to another worksheet.
    Effect::new(move |_| if let Some(source) = source.get() && state.source.get_untracked().is_none() {
        state.source.set(Some(source.name));
    });
    let (first, facts) = (session.following_with_budget::<query::Cells>(BUDGET), Asked::new(session));
    let read = Memo::new(move |before: Option<&Option<Read>>| {
        let before = before.cloned().flatten();
        let source = source.get();
        let settled = before.as_ref().is_some_and(|before| {
            Some(&before.source) == source.as_ref() && before.source.rows() > LONG && !before.facts.is_empty() && !state.overview.get()
        });
        let body = source.as_ref().and_then(Source::body).filter(|_| !settled);
        let top = first.at(body.map(|Area(first, last)| {
            let right = last.3.min(first.3 + model::COLUMNS as u32 - 1);
            let under = Area(Key(last.0, last.1, last.2 + 1, first.3), Key(last.0, last.1, last.2 + 2, right));
            let sample = Area(first, Key(last.0, last.1, last.2.min(first.2 + 11), right));
            query::Cells { interest: Interest::Areas(vec![sample, under]) }
        }));
        let answer = facts.at(body.zip(source.as_ref()).map(|(body, source)| (body.0, model::facts_of(source))));
        if settled {
            return before;
        }
        let (source, body) = (source?, body?);
        let held = before.filter(|before| before.source.name == source.name);
        let Live::Ready(top) = top else { return held };
        let (sample, under): (Vec<_>, Vec<_>) = top.body.cells.into_iter().partition(|cell| cell.at.2 <= body.1.2);
        let sample = model::cards(&source, &sample);
        let facts = match answer {
            Live::Ready(answer) => model::facts(&source, &answer, &sample),
            Live::Refused(_) => Vec::new(),
            _ => return held,
        };
        // The row under a list of plain cells is empty, or it would be a row of it. A card there must not join it to what comes next.
        let next = body.1.2 + if source.kind == Kind::Plain { 2 } else { 1 };
        Some(Read { facts, sample, blocked: source.kind != Kind::Named && under.iter().any(|cell| cell.at.2 == next && !cell.input.is_empty()), source })
    });
    let plan = Memo::new(move |_| read.with(|read| read.as_ref().and_then(|read| {
        let settled = state.settled.with(|settled| settled.get(&read.source.name).cloned());
        plan(read, &state.setting(&read.source), settled.as_ref())
    })));
    Effect::new(move |_| {
        let chosen = read.with(|read| read.as_ref().map(|read| read.source.clone())).zip(plan.with(|plan| plan.as_ref().map(|plan| plan.lanes)));
        if let Some((source, lanes)) = chosen && let Some(column) = source.columns.get(lanes.column) {
            let named = Named { column: column.clone(), month: lanes.month };
            if state.settled.with_untracked(|settled| settled.get(&source.name) != Some(&named)) {
                state.settled.update(|settled| { settled.insert(source.name.clone(), named); });
            }
        }
    });
    let shown = Memo::new(move |_| plan.get().filter(|_| !state.overview.get()));
    let axis = move |of: fn(&Plan) -> Option<Axis>| Memo::new(move |_| {
        let (plan, source) = shown.get().zip(read.with(|read| read.as_ref().map(|read| read.source.clone())))?;
        let axis = of(&plan)?;
        let added = if axis == plan.lanes { plan.added } else { Vec::new() };
        Some((source, axis, added))
    });
    let lanes = groups(session, state, read, axis(|plan| Some(plan.lanes)));
    let bands = groups(session, state, read, axis(|plan| plan.bands));
    let formats = session.following::<query::CellFormatFor>();
    let (asked, cells) = (Asked::new(session), session.following_with_budget::<query::Cells>(BUDGET));

    /// All that is settled before the engine says where the rows are.
    #[derive(Clone, PartialEq)]
    struct Frame { drawn: Drawn, formula: String }
    let locks = [Locks::new(session), Locks::new(session)];
    let frame = Memo::new(move |_| {
        let (read, plan) = (read.get()?, shown.get()?);
        let (source, facts) = (read.source, read.facts);
        let (counted, known) = lanes.get()?;
        let across = match plan.bands { Some(_) => Some(bands.get()?), None => None };
        let most = if state.every.get() { EVERY } else { model::LANES };
        let (lanes, other) = model::arranged(&counted, &known, most, plan.hide_empty);
        let (bands, other_bands) = across.map(|(counted, known)| model::arranged(&counted, &known, model::BANDS, true)).unwrap_or_default();
        let total = match plan.total {
            Some(column) => Some((column, format_of(formats, Some(source.cell(source.body()?.0.2, column)))?)),
            None => { format_of(formats, None); None }
        };
        let start = if plan.bands.is_some() { model::BAND_CARDS } else { model::CARDS };
        let limits: Vec<u32> = state.more.with(|more| lanes.iter().map(|lane| lane.text.clone()).chain([OTHER.to_owned()])
            .map(|lane| more.get(&lane).copied().unwrap_or(start)).collect());
        let mut only = state.only.get();
        only.written = written(&facts);
        let formula = model::places_of(&Ask {
            source: &source, lanes: (plan.lanes, &lanes), bands: plan.bands.map(|axis| (axis, &bands[..])), only: &only, total, most: &limits,
        });
        let body = source.body()?;
        let column = |axis: Axis| Area(source.cell(body.0.2, axis.column), source.cell(body.1.2, axis.column));
        let locked = [locks[0].hold(Some(column(plan.lanes))), locks[1].hold(plan.bands.map(column))];
        let free = model::begins(&facts).then(|| source.body().map(|body| body.0.2)).flatten();
        Some(Frame { formula, drawn: Drawn {
            source, plan, lanes, other, bands, other_bands, places: Vec::new(), lane_sums: Vec::new(), band_sums: Vec::new(), cards: BTreeMap::new(), free, blocked: read.blocked, locked,
        } })
    });
    let answer = Memo::new(move |_| {
        let at = frame.with(|frame| frame.as_ref().and_then(|frame| Some((frame.drawn.source.body()?.0, frame.formula.clone()))));
        match asked.at(at) {
            Live::Ready(answer) => Some(Ok(answer)),
            Live::Refused(reason) => Some(Err(dna_kit::refusal_text(reason))),
            _ => None,
        }
    });
    let drawn = Memo::new(move |before: Option<&Option<Drawn>>| {
        let frame = frame.get();
        let placed = frame.as_ref().and_then(|frame| {
            let Ok(answer) = answer.get()? else { return None };
            let across = frame.drawn.plan.bands.is_some();
            let high = if across { frame.drawn.bands.len() + 2 } else { 1 };
            let mut places = model::places(&frame.drawn.source, &answer, high);
            let band_sums = if across { places.pop()? } else { Vec::new() };
            let lane_sums = if across { places.iter_mut().filter_map(Vec::pop).collect() } else { Vec::new() };
            (places.len() == frame.drawn.lanes.len() + 1).then_some((places, lane_sums, band_sums))
        });
        let rows: BTreeSet<u32> = placed.iter().flat_map(|(places, ..)| places).flatten().flat_map(|place| place.rows.iter().copied()).collect();
        let areas = frame.as_ref().map(|frame| runs(&frame.drawn.source, &rows)).filter(|areas| !areas.is_empty());
        let none = areas.is_none();
        let read = cells.at(areas.map(|areas| query::Cells { interest: Interest::Areas(areas) }));
        let held = || before.cloned().flatten().filter(|before| read_same(before, state));
        let (Some(frame), Some((places, lane_sums, band_sums))) = (frame, placed) else { return held() };
        let cards = match read {
            Live::Ready(answer) => model::cards(&frame.drawn.source, &answer.body.cells),
            _ if none => Vec::new(),
            _ => return held(),
        };
        let mut drawn = frame.drawn;
        (drawn.places, drawn.lane_sums, drawn.band_sums) = (places, lane_sums, band_sums);
        drawn.cards = cards.into_iter().map(|card| (card.row, card)).collect();
        Some(drawn)
    });
    let refused = Memo::new(move |_| answer.get().and_then(Result::err).or_else(|| {
        read.with(|read| read.as_ref().is_some_and(|read| read.facts.is_empty())).then(|| "The columns of this list could not be read.".into())
    }));
    // The Row panel goes from card to card of what a filter leaves.
    Effect::new(move |_| {
        let rows = state.only.with(|only| !only.all()).then(|| drawn.with(|drawn| drawn.as_ref().map(|drawn| {
            (drawn.source.name.clone(), drawn.cards.keys().copied().collect::<Vec<_>>())
        }))).flatten();
        if state.filtered.with_untracked(|own| *own != rows) {
            state.filtered.set(rows);
        }
    });
    on_cleanup(move || { state.filtered.try_set(None); });
    Reading { lists, gone, read, plan, drawn, refused }
}

/// What the lane of all other values is called in the settings of the window.
pub(crate) const OTHER: &str = "\u{0}other";

fn read_same(before: &Drawn, state: State) -> bool {
    state.source.with(|name| name.as_ref().is_none_or(|name| name.eq_ignore_ascii_case(&before.source.name)))
}

/// The rows as areas of the worksheet, with rows that follow each other in one.
fn runs(source: &Source, rows: &BTreeSet<u32>) -> Vec<Area> {
    let last = source.columns.len().min(model::COLUMNS) - 1;
    let mut areas: Vec<Area> = Vec::new();
    for row in rows {
        match areas.last_mut() {
            Some(area) if area.1.2 + 1 == *row => area.1.2 = *row,
            _ => areas.push(Area(source.cell(*row, 0), source.cell(*row, last))),
        }
    }
    areas
}

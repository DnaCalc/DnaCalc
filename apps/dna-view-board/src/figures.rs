//! What a board shows of the rest of the workbook: cells, ranges and formulas above the lanes, in the head of each lane
//! and in the head of each card. The engine works them out, and the board's document keeps the formulas.
//!
//! On a card `[@Job]` is the card's own row, as in a formula of a table, also for a list that is no table. On a lane
//! `Lane` is the lane's value. References to cells and tables stand on anchors, so that they go where the cells go.

use crate::model::{self, Source, constant, quoted};
use crate::reading::Reading;
use crate::sources::{Asked, BUDGET, Known, Locks};
use crate::{edits, links};
use crate::state::State;
use calc_skin::address::{column_letters, quoted_sheet};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::ViewPartFacts;
use calc_skin::{AnchorId, Answer, Interest, SourceRef, TablePart, query};
use dna_formula_ui::editor::draft_grid_references;
use dna_kit::changes::{enter, submit, told};
use dna_kit::{Live, Session};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The most figures in each place.
const MOST: usize = 4;
/// How much of a range is shown.
const ROWS: u32 = 20;
const COLUMNS: u32 = 10;
/// The number of the card's row, and the value, in the formula that the engine gets. Nobody calls a name so.
const ROW: &str = "board_row_";
const VALUE: &str = "board_value_";

/// A part of a formula as it is kept: what was typed, or a reference that follows its cells or its table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Piece {
    Stands {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor: Option<AnchorId>,
        address: String,
        /// Where it stands, until the document has an anchor for it.
        #[serde(skip)]
        source: Option<SourceRef>,
    },
    Text(String),
}

impl Piece {
    /// Gives a new reference its anchor.
    pub(crate) fn bind(&mut self, to: &mut impl FnMut(SourceRef) -> Result<AnchorId, String>) -> Result<(), String> {
        if let Self::Stands { anchor: anchor @ None, source, .. } = self && let Some(source) = source.take() {
            *anchor = Some(to(source)?);
        }
        Ok(())
    }

    /// A reference whose cells were deleted reads no others that came in their place.
    pub(crate) fn lose(&mut self, gone: &impl Fn(AnchorId) -> bool) {
        if let Self::Stands { anchor: Some(anchor), address, .. } = self && gone(*anchor) {
            *address = "#REF!".into();
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Figure {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// A document that was written by hand can have the formula as one text.
    #[serde(deserialize_with = "whole_or_pieces")]
    pub formula: Vec<Piece>,
}

fn whole_or_pieces<'de, D: serde::Deserializer<'de>>(held: D) -> Result<Vec<Piece>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Held { Whole(String), Pieces(Vec<Piece>) }
    Ok(match Held::deserialize(held)? { Held::Whole(text) => vec![Piece::Text(text)], Held::Pieces(pieces) => pieces })
}

impl Figure {
    pub(crate) fn text(&self) -> String {
        self.formula.iter().map(|piece| match piece { Piece::Text(text) => text, Piece::Stands { address, .. } => address }.as_str()).collect()
    }
}

/// Where a figure stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum At {
    Head,
    Lane,
    /// A row across the lanes, by the board's second column.
    Across,
    Card,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Figures {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    head: Vec<Figure>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    lanes: Vec<Figure>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    across: Vec<Figure>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cards: Vec<Figure>,
}

impl Figures {
    pub(crate) fn is_empty(&self) -> bool {
        [&self.head, &self.lanes, &self.across, &self.cards].into_iter().all(Vec::is_empty)
    }

    pub(crate) fn of(&self, at: At) -> &[Figure] {
        match at { At::Head => &self.head, At::Lane => &self.lanes, At::Across => &self.across, At::Card => &self.cards }
    }

    pub(crate) fn of_mut(&mut self, at: At) -> &mut Vec<Figure> {
        match at { At::Head => &mut self.head, At::Lane => &mut self.lanes, At::Across => &mut self.across, At::Card => &mut self.cards }
    }

    fn pieces(&mut self) -> impl Iterator<Item = &mut Piece> {
        [&mut self.head, &mut self.lanes, &mut self.across, &mut self.cards].into_iter().flatten().flat_map(|figure| &mut figure.formula)
    }

    pub(crate) fn bind(&mut self, mut to: impl FnMut(SourceRef) -> Result<AnchorId, String>) -> Result<(), String> {
        self.pieces().try_for_each(|piece| piece.bind(&mut to))
    }

    /// Takes a formula that was written as one text apart, so that its references follow their cells from now on.
    pub(crate) fn part(&mut self, part: impl Fn(&str) -> Vec<Piece>) {
        for figure in [&mut self.head, &mut self.lanes, &mut self.across, &mut self.cards].into_iter().flatten() {
            if let [Piece::Text(text)] = &figure.formula[..] {
                figure.formula = part(text);
            }
        }
    }

    pub(crate) fn lose(&mut self, gone: impl Fn(AnchorId) -> bool) {
        self.pieces().for_each(|piece| piece.lose(&gone));
    }
}

/// An address as it is written in a formula, with whole columns and rows by their letters or numbers. `fixed` is one
/// that stays where it is when the formula is filled down.
fn address(sheet: &str, Area(first, last): Area, spill: bool, fixed: bool) -> String {
    let sign = if fixed { "$" } else { "" };
    let part = |at: Key| (format!("{sign}{}", column_letters(at.3)), format!("{sign}{}", at.2));
    let (a, b) = (part(first), part(last));
    let cells = if spill {
        format!("{}{}#", a.0, a.1)
    } else if first == last {
        format!("{}{}", a.0, a.1)
    } else if first.2 == 1 && last.2 == 1_048_576 {
        format!("{}:{}", a.0, b.0)
    } else if first.3 == 1 && last.3 == 16_384 {
        format!("{}:{}", a.1, b.1)
    } else {
        format!("{}{}:{}{}", a.0, a.1, b.0, b.1)
    };
    format!("{}!{cells}", quoted_sheet(sheet))
}

/// The cells that a kept reference stands for now.
pub(crate) fn area(piece: &Piece, sheets: &[(Sheet, String)], known: &Known) -> Option<Area> {
    let Piece::Stands { address, .. } = piece else { return None };
    let at = Key(sheets.first()?.0.0, sheets.first()?.0.1, 1, 1);
    draft_grid_references(&format!("={address}"), at, sheets, &known.tables, &[], None).first()?.1.first().copied()
}

/// A typed formula with its references apart. One without a worksheet's name is about the worksheet of the list.
pub(crate) fn pieces(text: &str, at: Key, sheets: &[(Sheet, String)], known: &Known) -> Vec<Piece> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let part = |from: usize, to: usize| String::from_utf16_lossy(&units[from..to]);
    let mut made = Vec::new();
    let mut from = 0;
    for (span, areas) in draft_grid_references(text, at, sheets, &known.tables, &[], None) {
        let (start, end) = (span.start, span.start + span.len);
        let own = part(start, end);
        let [area] = areas[..] else { continue };
        // The card's own row is no place in the workbook.
        if start < from || own.contains('@') {
            continue;
        }
        let table = known.tables.iter().find(|table| own.split('[').next().is_some_and(|name| name.eq_ignore_ascii_case(&table.name)));
        let (address, source) = if let Some(table) = table {
            (own, SourceRef::Table { name: table.name.clone(), part: TablePart::All })
        } else if own.contains('[') {
            continue;
        } else {
            let sheet = Sheet(area.0.0, area.0.1);
            let Some((_, name)) = sheets.iter().find(|(held, _)| *held == sheet) else { continue };
            let spill = own.ends_with('#');
            let source = if spill { SourceRef::Spill { anchor: area.0 } } else { SourceRef::Cells { sheet, areas: vec![area] } };
            (address(name, area, spill, false), source)
        };
        if start > from {
            made.push(Piece::Text(part(from, start)));
        }
        made.push(Piece::Stands { anchor: None, address, source: Some(source) });
        from = end;
    }
    if from < units.len() {
        made.push(Piece::Text(part(from, units.len())));
    }
    made
}

/// The formula of a card, with the row it is about as [`ROW`]. `source` is the list of the card; without one the formula
/// has no row.
pub(crate) fn rows_own(formula: &str, source: Option<&Source>) -> Result<String, String> {
    let marks: Vec<char> = formula.chars().collect();
    let mut made = String::new();
    let mut at = 0;
    while at < marks.len() {
        let mark = marks[at];
        if mark == '"' || mark == '\'' {
            let end = marks[at + 1..].iter().position(|own| *own == mark).map_or(marks.len(), |end| at + end + 2);
            made.extend(&marks[at..end]);
            at = end;
            continue;
        }
        if mark != '[' {
            made.push(mark);
            at += 1;
            continue;
        }
        // To the bracket that closes this one. An apostrophe stands before a bracket that is part of a name.
        let (mut depth, mut end) = (0, at);
        loop {
            match marks.get(end) {
                None => return Err("A bracket in the formula is not closed.".into()),
                Some('\'') => end += 1,
                Some('[') => depth += 1,
                Some(']') => depth -= 1,
                _ => {}
            }
            end += 1;
            if depth == 0 { break }
        }
        let inside: String = marks[at + 1..end - 1].iter().collect();
        at = end;
        if inside.to_lowercase().contains("#this row") {
            return Err("Write [@Column] for a value of the card's own row.".into());
        }
        let Some(column) = inside.strip_prefix('@') else {
            made.push_str(&format!("[{inside}]"));
            continue;
        };
        let Some(source) = source else {
            return Err(format!("[{inside}] is a value of a card's row, and this formula has no card. On a lane, Lane stands for its value."));
        };
        let column = column.trim();
        let column = column.strip_prefix('[').and_then(|column| column.strip_suffix(']')).unwrap_or(column);
        let mut name = String::new();
        let mut letters = column.chars();
        while let Some(letter) = letters.next() {
            match letter {
                '\'' => name.extend(letters.next()),
                '[' | ']' => return Err(format!("[{inside}] is more than one column. Write one column for each [@Column].")),
                _ => name.push(letter),
            }
        }
        let Some(column) = source.column(name.trim()) else {
            return Err(if name.trim().is_empty() { "Write the name of a column after the @.".into() } else { format!("{} has no column {}.", source.name, name.trim()) });
        };
        // `Jobs[@Job]` is the same as `[@Job]` on the board of Jobs, and another list has no row of this card.
        let before: String = made.chars().rev().take_while(|own| own.is_alphanumeric() || matches!(own, '_' | '.' | '\\')).collect::<Vec<_>>().into_iter().rev().collect();
        if !before.is_empty() {
            if !before.eq_ignore_ascii_case(&source.name) {
                return Err(format!("{before}[{inside}] is a row of {before}, and the card is a row of {}.", source.name));
            }
            made.truncate(made.len() - before.len());
        }
        made.push_str(&format!("INDEX({},{ROW})", source.reads(column)));
    }
    Ok(made)
}

/// The functions whose result is measured as what they read first.
const KEEP: [&str; 21] = [
    "SUM", "SUMIFS", "SUBTOTAL", "AVERAGE", "AVERAGEIFS", "MEDIAN", "MIN", "MAX", "MINIFS", "MAXIFS", "LARGE", "SMALL", "ABS", "ROUND", "FILTER", "SORT",
    "UNIQUE", "TAKE", "DROP", "IFERROR", "XLOOKUP",
];

/// Whether the result has the number format of the first cells the formula reads: a sum of money is money, while a count
/// of it and a share of it are not.
pub(crate) fn keeps_format(formula: &str) -> bool {
    let (mut depth, mut word, mut text) = (0, String::new(), None);
    for mark in formula.trim_start().trim_start_matches('=').chars() {
        if let Some(end) = text {
            if mark == end { text = None }
            continue;
        }
        match mark {
            '"' | '\'' => text = Some(mark),
            '(' => {
                if depth == 0 && !word.is_empty() && !KEEP.iter().any(|own| own.eq_ignore_ascii_case(&word)) {
                    return false;
                }
                depth += 1;
            }
            '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '*' | '/' | '^' | '&' | '=' | '<' | '>' | '%' if depth == 0 => return false,
            _ => {}
        }
        if mark.is_alphanumeric() || mark == '.' || mark == '_' { word.push(mark) } else { word.clear() }
    }
    true
}

/// The formula's value as text, cell by cell.
fn shown(formula: &str, format: &str) -> String {
    format!("LET({VALUE},{},IF(ISNUMBER({VALUE}),TEXT({VALUE},{}),{VALUE}&\"\"))", body(formula), quoted(format))
}

fn body(formula: &str) -> &str {
    formula.trim().trim_start_matches('=').trim()
}

/// Asks for the value of one formula.
pub(crate) fn one(formula: &str, format: &str) -> String {
    format!("=LET({VALUE},{},TAKE({VALUE},MIN(ROWS({VALUE}),{}),MIN(COLUMNS({VALUE}),{COLUMNS})))", shown(formula, format), ROWS + 1)
}

/// Asks for the value of one formula for each of `over`. More than one value of a card or lane stand after each other.
pub(crate) fn each(formula: &str, format: &str, name: &str, over: &[String]) -> String {
    format!("=MAP({{{}}},LAMBDA({name},TEXTJOIN(\", \",TRUE,{})))", over.join(";"), shown(formula, format))
}

/// The value as rows of texts.
pub(crate) fn rows(literal: &str) -> Vec<Vec<String>> {
    let values = model::values(literal);
    if values.is_empty() {
        return vec![vec![literal.to_owned()]];
    }
    let (mut inside, mut high) = (false, 1);
    for mark in literal.chars() {
        match mark {
            '"' => inside = !inside,
            ';' if !inside => high += 1,
            _ => {}
        }
    }
    values.chunks(values.len().div_ceil(high)).map(<[String]>::to_vec).collect()
}

pub(crate) type Answers = Vec<(String, Result<BTreeMap<String, String>, String>)>;

/// The figures of the lanes and cards that are drawn, each by the lane's value or the card's row.
#[derive(Clone, Copy)]
pub(crate) struct Shown {
    pub lanes: Memo<Answers>,
    pub across: Memo<Answers>,
    pub cards: Memo<Answers>,
}

fn setting(state: State, reading: Reading) -> Option<(Source, Figures)> {
    let source = reading.read.with(|read| read.as_ref().map(|read| read.source.clone()))?;
    let figures = state.setting(&source).figures;
    Some((source, figures))
}

/// The number format for a formula's result: that of the first cells it reads, where the result is of the same kind.
fn first_read(session: Session, text: &str, at: Key, known: &Known, source: &Source) -> Option<Key> {
    if !keeps_format(text) {
        return None;
    }
    let sheets = sheets(session);
    let read = draft_grid_references(text, at, &sheets, &known.tables, &[], None);
    // A lookup gives a value of the last cells it reads.
    let looks_up = body(text).get(..8).is_some_and(|word| word.eq_ignore_ascii_case("XLOOKUP("));
    let read = if looks_up { read.last() } else { read.first() }.and_then(|(span, areas)| {
        let units: Vec<u16> = text.encode_utf16().collect();
        let (first, own) = (areas.first()?.0, String::from_utf16_lossy(&units[span.start..span.start + span.len]));
        // A list begins with its headers, unless only its data is read.
        let headers = known.tables.iter().find(|table| own.eq_ignore_ascii_case(&format!("{}[#All]", table.name))).map_or(0, |table| table.headers);
        Some(Key(first.0, first.1, first.2 + headers, first.3))
    });
    let name = || {
        body(text).split(|mark: char| !mark.is_alphanumeric() && !matches!(mark, '_' | '.'))
            .find_map(|word| known.names.iter().find(|(name, ..)| name.eq_ignore_ascii_case(word))).map(|(_, area, _)| area.0)
    };
    let column = || {
        let after = text.split_once("[@")?.1.trim_start_matches('[');
        Some(source.cell(source.body()?.0.2, source.column(after.split(']').next()?)?))
    };
    // The card's own value stands before or after what else it reads.
    let own_first = text.find("[@").is_some_and(|own| !text[..own].contains(['!', '(']));
    if own_first { column() } else { read.or_else(name).or_else(column) }
}

pub(crate) fn sheets(session: Session) -> Vec<(Sheet, String)> {
    session.summary().into_iter().flat_map(|book| book.sheets).map(|sheet| (sheet.sheet, sheet.name)).collect()
}

/// One formula with what it is asked for. The answer before stays until the next is there.
fn asking(
    session: Session, state: State, reading: Reading, place: At, over: impl Fn() -> Vec<(String, String)> + Copy + Send + Sync + 'static,
) -> Memo<Answers> {
    let asked: Vec<_> = (0..MOST).map(|_| (Asked::new(session), session.following::<query::CellFormatFor>())).collect();
    Memo::new(move |before: Option<&Answers>| {
        let held = setting(state, reading).and_then(|(source, figures)| Some((source, figures, reading.lists.with(|lists| lists.as_ref().map(|lists| lists.known.clone()))?)));
        let over = over();
        let mut made = Vec::new();
        for (index, (asked, formats)) in asked.iter().enumerate() {
            let figure = held.as_ref().and_then(|(source, figures, known)| Some((source, figures.of(place).get(index)?, known))).filter(|_| !over.is_empty());
            let Some((source, figure, known)) = figure else {
                asked.at(None);
                continue;
            };
            let Some(Area(at, _)) = source.body() else { continue };
            let text = figure.text();
            let formula = match rows_own(&text, (place == At::Card).then_some(source)) {
                Ok(formula) => formula,
                Err(reason) => {
                    asked.at(None);
                    made.push((figure.label.clone(), Err(reason)));
                    continue;
                }
            };
            let first = first_read(session, &text, at, known, source);
            let format = format(*formats, first);
            let keys: Vec<String> = over.iter().map(|(_, constant)| constant.clone()).collect();
            let answer = asked.at(format.map(|format| (at, each(&formula, &format, match place { At::Card => ROW, At::Across => "Across", _ => "Lane" }, &keys))));
            made.push((figure.label.clone(), match answer {
                Live::Ready(answer) => {
                    let values = model::values(&answer);
                    // One error for all stands for each.
                    let value = |at: usize| values.get(at).cloned().unwrap_or_else(|| answer.clone());
                    Ok(over.iter().enumerate().map(|(at, (key, _))| (key.clone(), value(at))).collect())
                }
                Live::Refused(reason) => Err(dna_kit::refusal_text(reason)),
                _ => before.and_then(|before| before.get(index)).filter(|(label, _)| *label == figure.label).map_or_else(|| Ok(BTreeMap::new()), |(_, held)| held.clone()),
            }));
        }
        made
    })
}

/// The number format of a cell, `None` while it is on its way. Without a cell it is General.
fn format(formats: dna_kit::Following<query::CellFormatFor>, at: Option<Key>) -> Option<String> {
    let asked = formats.at(at.map(|at| query::CellFormatFor { areas: vec![Area(at, at)], active: at }));
    if at.is_none() {
        return Some("General".into());
    }
    match asked {
        Live::Ready(facts) => Some(facts.body.common.number_format.unwrap_or_else(|| "General".into())),
        Live::Refused(_) => Some("General".into()),
        _ => None,
    }
}

/// Follows the figures of the lanes and cards that are on the board, for the parts that are drawn under it.
pub(crate) fn follow(session: Session, state: State, reading: Reading) -> Shown {
    let values = |groups: &[model::Group]| groups.iter().filter(|group| group.open() && group.entry.encode_utf16().count() < model::LONG_TEXT)
        .map(|group| (group.entry.clone(), constant(&group.entry))).collect::<Vec<_>>();
    let lanes = asking(session, state, reading, At::Lane, move || reading.drawn.with(|drawn| drawn.as_ref().map(|drawn| values(&drawn.lanes))).unwrap_or_default());
    let across = asking(session, state, reading, At::Across, move || reading.drawn.with(|drawn| drawn.as_ref().map(|drawn| values(&drawn.bands))).unwrap_or_default());
    let cards = asking(session, state, reading, At::Card, move || {
        reading.drawn.with(|drawn| drawn.as_ref().and_then(|drawn| {
            let first = drawn.source.body()?.0.2;
            Some(drawn.cards.keys().map(|row| (row.to_string(), (row - first + 1).to_string())).collect())
        })).unwrap_or_default()
    });
    Shown { lanes, across, cards }
}

fn line(answers: Memo<Answers>, key: String, place: &'static str) -> impl IntoView {
    let values = Memo::new(move |_| answers.with(|answers| {
        answers.iter().map(|(label, held)| (label.clone(), held.as_ref().map(|held| held.get(&key).cloned().unwrap_or_default()).map_err(Clone::clone))).collect::<Vec<_>>()
    }));
    move || (!values.with(Vec::is_empty)).then(|| view! {
        <p class="dna-board-figures" data-board-figures=place>
            {values.get().into_iter().map(|(label, value)| {
                let (text, title) = match value { Ok(text) => (text, None), Err(reason) => ("Not shown".into(), Some(reason)) };
                // A card or lane without a value, such as one with no limit, shows no label for it.
                (!text.is_empty()).then(|| view! { <span>{(!label.is_empty()).then(|| view! { <small>{label}</small> })}<b title=title>{text}</b></span> })
            }).collect_view()}
        </p>
    })
}

/// The figures in the head of a lane.
pub(crate) fn lane(entry: String) -> Option<impl IntoView> {
    Some(line(use_context::<Shown>()?.lanes, entry, "lane"))
}

/// The figures of a row across the lanes.
pub(crate) fn across(entry: String) -> Option<impl IntoView> {
    Some(line(use_context::<Shown>()?.across, entry, "across"))
}

/// The figures in the head of a card.
pub(crate) fn card(row: u32) -> Option<impl IntoView> {
    Some(line(use_context::<Shown>()?.cards, row.to_string(), "card"))
}

/// The figures above the lanes.
pub(crate) fn head(session: Session, state: State, reading: Reading) -> impl IntoView {
    let count = Memo::new(move |_| if state.overview.get() { 0 } else { setting(state, reading).map_or(0, |(_, figures)| figures.head.len()) });
    move || (count.get() > 0).then(|| view! {
        <div class="dna-board-top" data-board="top">
            {(0..count.get().min(MOST)).map(|index| top(session, state, reading, index)).collect_view()}
        </div>
    })
}

fn top(session: Session, state: State, reading: Reading, index: usize) -> impl IntoView {
    let (asked, formats, cells) = (Asked::new(session), session.following::<query::CellFormatFor>(), session.following_with_budget::<query::Cells>(BUDGET));
    let locks = Locks::new(session);
    let value = Memo::new(move |before: Option<&(String, Result<Vec<Vec<Shows>>, String>)>| {
        let held = || before.cloned().unwrap_or_else(|| (String::new(), Ok(Vec::new())));
        let Some((source, figures)) = setting(state, reading) else { return held() };
        let Some(figure) = figures.head.get(index) else { return held() };
        let Some(known) = reading.lists.with(|lists| lists.as_ref().map(|lists| lists.known.clone())) else { return held() };
        let Some(Area(at, _)) = source.body() else { return held() };
        let text = figure.text();
        let answer = |shown| (figure.label.clone(), shown);
        let formula = match rows_own(&text, None) { Ok(formula) => formula, Err(reason) => return answer(Err(reason)) };
        // Cells are shown as their worksheet shows them, each with its own number format.
        let area = plain_cells(session, &text, at, &known);
        let first = first_read(session, &text, at, &known, &source).filter(|_| area.is_none());
        let format = format(formats, first);
        let asked = asked.at(area.is_none().then_some(format).flatten().map(|format| (at, one(&formula, &format))));
        let read = cells.at(area.map(|Area(first, last)| {
            let last = Key(last.0, last.1, last.2.min(first.2 + ROWS), last.3.min(first.3 + COLUMNS - 1));
            query::Cells { interest: Interest::Area(Area(first, last)) }
        }));
        if let Some(Area(first, last)) = area {
            return match read {
                Live::Ready(read) => {
                    let alone = first == last;
                    let open = edits::writable(session) && !state.setting(&source).fixed.values && !locks.hold(Some(Area(first, last)));
                    let text = |row, column| {
                        let cell = read.body.cells.iter().find(|cell| (cell.at.2, cell.at.3) == (row, column));
                        // A typed number or date can be changed here. A text is more often a label, unless it stands alone.
                        let value = cell.is_none_or(|cell| !cell.input.starts_with('=') && cell.spill.is_none())
                            && (alone || cell.is_some_and(|cell| matches!(cell.shown.value, calc_skin::RawValue::Number { .. })));
                        Shows {
                            text: cell.map(|cell| cell.text.clone()).unwrap_or_default(),
                            entry: (open && value).then(|| (Key(first.0, first.1, row, column), cell.map(|cell| cell.input.clone()).unwrap_or_default())),
                        }
                    };
                    answer(Ok((first.2..=last.2.min(first.2 + ROWS)).map(|row| (first.3..=last.3.min(first.3 + COLUMNS - 1)).map(|column| text(row, column)).collect()).collect()))
                }
                Live::Refused(reason) => answer(Err(dna_kit::refusal_text(reason))),
                _ => held(),
            };
        }
        match asked {
            Live::Ready(literal) => answer(Ok(rows(&literal).into_iter().map(|row| row.into_iter().map(|text| Shows { text, entry: None }).collect()).collect())),
            Live::Refused(reason) => answer(Err(dna_kit::refusal_text(reason))),
            _ => held(),
        }
    });
    move || {
        let (label, shown) = value.get();
        let name = (!label.is_empty()).then(|| view! { <small>{label}</small> });
        let body = match shown {
            Err(reason) => view! { <b class="dna-board-refused" title=reason.clone()>"Not shown"</b><small>{reason}</small> }.into_any(),
            Ok(rows) if rows.len() == 1 && rows[0].len() == 1 => view! { <b>{shows(session, rows[0][0].clone())}</b> }.into_any(),
            Ok(mut rows) => {
                let more = rows.len() > ROWS as usize;
                rows.truncate(ROWS as usize);
                view! {
                    <div><table><tbody>{rows.into_iter().map(|row| view! { <tr>{row.into_iter().map(|held| {
                        let text = &held.text;
                        let number = text.chars().any(|mark| mark.is_ascii_digit()) && !text.chars().any(|mark| mark.is_lowercase());
                        view! { <td class:dna-board-number=number>{shows(session, held)}</td> }
                    }).collect_view()}</tr> }).collect_view()}</tbody></table></div>
                    {more.then(|| view! { <small>{format!("The first {ROWS} rows")}</small> })}
                }.into_any()
            }
        };
        view! { <section data-board-top=index.to_string()>{name}{body}</section> }
    }
}

/// What stands above the lanes for one cell. `entry` is there when its value can be changed: where it is, and what the cell
/// would edit.
#[derive(Clone, Debug, Default, PartialEq)]
struct Shows {
    text: String,
    entry: Option<(Key, String)>,
}

fn shows(session: Session, held: Shows) -> AnyView {
    let Some((at, input)) = held.entry else { return held.text.into_any() };
    let (text, shown, before) = (held.text.clone(), held.text, StoredValue::new(input));
    let set = |event: &leptos::web_sys::FocusEvent, text: &str| event_target::<leptos::web_sys::HtmlInputElement>(event).set_value(text);
    let wide = text.chars().count().clamp(3, 24) + 1;
    view! {
        <input type="text" class="dna-board-entry" data-board-entry=format!("{}{}", column_letters(at.3), at.2) title="Type another value to change the cell"
            prop:value=text style:width=format!("{wide}ch") spellcheck="false" autocomplete="off"
            on:focus=move |event| before.with_value(|input| set(&event, input))
            on:blur=move |event| set(&event, &shown)
            on:keydown=|event| {
                event.stop_propagation();
                let field = event_target::<leptos::web_sys::HtmlInputElement>(&event);
                match event.key().as_str() {
                    "Enter" => { let _ = field.blur(); }
                    "Escape" => { field.set_value(&field.default_value()); let _ = field.blur(); }
                    _ => {}
                }
            }
            on:change=move |event| {
                let text = event_target_value(&event);
                if before.with_value(|input| *input != text) {
                    told(session, submit(session, "Change a value above the lanes", vec![enter(at, text)], || {}));
                }
            } />
    }.into_any()
}

/// The cells of a formula that is nothing but cells, or the name of cells. How far a spill goes only the engine knows.
fn plain_cells(session: Session, text: &str, at: Key, known: &Known) -> Option<Area> {
    let own = body(text);
    if let Some((_, area, spill)) = known.names.iter().find(|(name, ..)| name.eq_ignore_ascii_case(own)) {
        return (!spill).then_some(*area);
    }
    let references = draft_grid_references(text, at, &sheets(session), &known.tables, &[], None);
    let [(span, areas)] = &references[..] else { return None };
    let [area] = areas[..] else { return None };
    (!own.ends_with('#') && span.len == own.encode_utf16().count()).then_some(area)
}

/// Keeps where the headers of a list stand, so that it is among the lists of the workbook. Gives what it is called.
pub(crate) fn point_out(session: Session, state: State, reading: Reading, text: &str) -> Result<String, String> {
    let known = reading.lists.with_untracked(|lists| lists.as_ref().map(|lists| lists.known.clone())).unwrap_or_default();
    let (sheets, here) = (untrack(|| sheets(session)), untrack(|| session.active_sheet()).ok_or("The workbook has no worksheet.")?);
    let text = text.trim().trim_start_matches('=');
    let found = pieces(&format!("={text}"), Key(here.0, here.1, 1, 1), &sheets, &known);
    let [Piece::Text(sign), piece @ Piece::Stands { .. }] = &found[..] else {
        return Err("Write the cells of the headers, such as Sheet1!B4:F4.".into());
    };
    let area = area(piece, &sheets, &known).filter(|_| sign == "=").ok_or("Write the cells of the headers, such as Sheet1!B4:F4.")?;
    if area.1.3 == area.0.3 {
        return Err("A list has two columns or more. Write all cells of its headers, such as Sheet1!B4:F4.".into());
    }
    if let Some(list) = reading.lists.with_untracked(|lists| lists.as_ref().and_then(|lists| lists.all.iter().find(|list| model::within(list.area, area.0) && list.kind == model::Kind::Table).cloned())) {
        return Err(format!("Those cells belong to the table {}, which is among the lists.", list.name));
    }
    let (_, sheet) = sheets.iter().find(|(sheet, _)| (sheet.0, sheet.1) == (area.0.0, area.0.1)).ok_or("The workbook has no such worksheet.")?;
    let name = crate::sources::apart(sheet, area.0);
    let piece = piece.clone();
    if !state.heads.with_untracked(|heads| heads.iter().any(|own| matches!((own, &piece), (Piece::Stands { address: own, .. }, Piece::Stands { address, .. }) if own == address))) {
        state.heads.update(|heads| heads.push(piece));
    }
    Ok(name)
}

/// Sets a figure, adds one after the last, or removes the one that has no formula any more.
pub(crate) fn change(session: Session, state: State, reading: Reading, place: At, index: usize, label: String, formula: String) -> Result<(), String> {
    let (source, _) = untrack(|| setting(state, reading)).ok_or("Choose a list first.")?;
    let known = reading.lists.with_untracked(|lists| lists.as_ref().map(|lists| lists.known.clone())).unwrap_or_default();
    let formula = formula.trim();
    let figure = if formula.is_empty() { None } else {
        let text = if formula.starts_with('=') { formula.to_owned() } else { format!("={formula}") };
        rows_own(&text, (place == At::Card).then_some(&source))?;
        let at = source.body().ok_or("The list has no rows.")?.0;
        Some(Figure { label: label.trim().to_owned(), formula: pieces(&text, at, &untrack(|| sheets(session)), &known) })
    };
    state.set(session, &source, |setting| {
        let own = setting.figures.of_mut(place);
        match (figure, index < own.len()) {
            (Some(figure), true) => own[index] = figure,
            (Some(figure), false) => own.push(figure),
            (None, true) => { own.remove(index); }
            (None, false) => {}
        }
    });
    Ok(())
}

const PLACES: [(At, &str, &str, &str, &str); 4] = [
    (At::Head, "head", "Above the lanes", "Cells, a name or a formula.", "=Overview!A1:B4"),
    (At::Lane, "lane", "On each lane", "Lane stands for the lane's value.", "=SUMIFS(Budget[Amount],Budget[Stage],Lane)"),
    (At::Across, "across", "On each row across", "Across stands for the value of the row.", "=SUMIFS(Team[Hours],Team[Name],Across)"),
    (At::Card, "card", "On each card", "[@Column] is the card's own row.", "=SUMIFS(Hours[Hours],Hours[Job],[@Job])"),
];

/// Where the person chooses what the board shows of the workbook.
pub(crate) fn menu(session: Session, state: State, reading: Reading) -> impl IntoView {
    // The rest of the workbook is looked at only while the person chooses.
    let open = RwSignal::new(false);
    let bands = Memo::new(move |_| reading.plan.with(|plan| plan.as_ref().is_some_and(|plan| plan.bands.is_some())));
    view! {
        <details class="dna-board-card-menu dna-board-figure-menu" data-board="figure-menu" on:toggle=move |event| {
            open.set(event_target::<leptos::web_sys::HtmlDetailsElement>(&event).open());
        }>
            <summary title="Cells and formulas of the workbook on this board">"Figures"</summary>
            <div on:keydown=|event| event.stop_propagation()>
                {PLACES.map(|(place, id, name, note, example)| move || (place != At::Across || bands.get())
                    .then(|| section(session, state, reading, open, place, id, name, note, example))).into_iter().collect_view()}
            </div>
        </details>
    }
}

/// Figures that the workbook already has the lists for. One press adds one.
fn offers(session: Session, state: State, reading: Reading, place: At, held: Vec<Figure>) -> AnyView {
    let lists = links::known(reading);
    let offer = move |note: String, all: Vec<(String, String, String)>| {
        let all: Vec<_> = all.into_iter().filter(|(_, _, formula)| !held.iter().any(|own| own.text() == *formula)).take(10).collect();
        (!all.is_empty()).then(|| view! {
            <p class="dna-board-offers"><span>{note}</span>{all.into_iter().map(|(name, label, formula)| view! {
                <button type="button" data-board-offer=name.clone() title=formula.clone()
                    on:click=move |_| told(session, change(session, state, reading, place, MOST, label.clone(), formula.clone()))>{format!("+ {name}")}</button>
            }).collect_view()}</p>
        })
    };
    match place {
        At::Head => ().into_any(),
        At::Lane | At::Across => {
            let name = if place == At::Lane { "Lane" } else { "Across" };
            let found = links::of_lanes(session, lists, links::groups(reading, place == At::Across));
            (move || found.get().into_iter().map(|(list, key)| {
                let all = (0..list.columns.len()).filter(|column| *column != key).map(|column| {
                    let (label, formula) = links::lane_figure(&list, key, column, name);
                    (label.clone(), label, formula)
                }).collect();
                offer(format!("{} has a row for each of these:", list.name), all)
            }).collect_view()).into_any()
        }
        At::Card => {
            let own = Memo::new(move |_| reading.read.with(|read| read.as_ref().map(|read| read.source.clone())));
            let found = links::numbers(session, links::of_rows(session, lists, own));
            (move || own.get().map(|source| found.get().into_iter().map(|(link, sums)| {
                let mut all: Vec<_> = sums.into_iter().map(|column| {
                    let (label, formula) = links::figure(&source, &link, Some(column));
                    (format!("Sum of {label}"), label, formula)
                }).collect();
                let (label, formula) = links::figure(&source, &link, None);
                all.push(("Number of rows".into(), label, formula));
                offer(format!("{} has rows for each {}:", link.list.name, source.columns[link.own]), all)
            }).collect_view())).into_any()
        }
    }
}

/// The formula of a figure for a column of the worksheet. A figure reads the same cells for each card, so its references
/// stay where they are in each row.
fn in_column(figure: &Figure, sheets: &[(Sheet, String)], known: &Known, body: Option<Area>) -> String {
    let parted = match (&figure.formula[..], body) {
        ([Piece::Text(text)], Some(body)) => pieces(text, body.0, sheets, known),
        _ => figure.formula.clone(),
    };
    parted.iter().map(|piece| match piece {
        Piece::Text(text) => text.clone(),
        Piece::Stands { address: own, .. } => (!own.contains('[')).then(|| area(piece, sheets, known)).flatten()
            .and_then(|area| Some((area, sheets.iter().find(|(sheet, _)| *sheet == Sheet(area.0.0, area.0.1))?)))
            .filter(|_| own.contains('!'))
            .map_or_else(|| own.clone(), |(area, (_, name))| address(name, area, own.ends_with('#'), true)),
    }).collect()
}

/// Makes a card's figure a column of the table. The card then shows that column.
fn to_column(session: Session, state: State, reading: Reading, index: usize) -> Result<(), String> {
    let (source, figures) = untrack(|| setting(state, reading)).ok_or("Choose a list first.")?;
    let figure = figures.cards.get(index).ok_or("This figure is gone.")?.clone();
    let plan = reading.plan.get_untracked().ok_or("Choose a list first.")?;
    let shown: Vec<String> = plan.fields.iter().map(|field| source.columns[*field].clone()).collect();
    let (own, list, name) = (source.clone(), source.clone(), figure.label.clone());
    let known = reading.lists.with_untracked(|lists| lists.as_ref().map(|lists| lists.known.clone())).unwrap_or_default();
    // The new column can move the cells that the figure reads, so its references are written once the column is there.
    let text = move |part: Option<&Answer<ViewPartFacts>>| {
        let held = part.and_then(|part| crate::state::held(session, part, &list.name))
            .and_then(|setting| setting.figures.cards.get(index).cloned()).filter(|held| held.label == figure.label && held.formula.len() == figure.formula.len());
        in_column(&held.unwrap_or(figure), &untrack(|| sheets(session)), &known, list.body())
    };
    edits::add_column(session, &source, &name.clone(), text, move |column| {
        state.set(session, &own, |setting| {
            let cards = &mut setting.figures.cards;
            let at = if cards.get(index).is_some_and(|held| held.label == name) { Some(index) } else { cards.iter().position(|held| held.label == name) };
            if let Some(at) = at { cards.remove(at); }
            setting.fields = Some(shown.into_iter().chain([column]).collect());
        });
    })
}

#[allow(clippy::too_many_arguments)]
fn section(session: Session, state: State, reading: Reading, open: RwSignal<bool>, place: At, id: &'static str, name: &'static str, note: &'static str, example: &'static str) -> impl IntoView {
    let held = Memo::new(move |_| setting(state, reading).map(|(_, figures)| figures.of(place).to_vec()).unwrap_or_default());
    // The workbook's own name Lane is another thing than the lane.
    let taken = move || place == At::Lane && reading.lists.with(|lists| lists.as_ref().is_some_and(|lists| {
        lists.known.names.iter().any(|(name, ..)| name.eq_ignore_ascii_case("Lane"))
    }));
    let row = move |index: usize, figure: Option<Figure>| {
        let (label, formula) = (NodeRef::<leptos::html::Input>::new(), NodeRef::<leptos::html::Input>::new());
        let new = figure.is_none();
        let column = !new && place == At::Card && reading.read.with_untracked(|read| read.as_ref().is_some_and(|read| read.source.kind == model::Kind::Table));
        let (own_label, own_formula) = figure.map(|figure| (figure.label.clone(), figure.text())).unwrap_or_default();
        let enter = move || {
            let text = |field: NodeRef<leptos::html::Input>| field.get_untracked().map(|field| field.value()).unwrap_or_default();
            told(session, change(session, state, reading, place, index, text(label), text(formula)));
        };
        view! {
            <form class="dna-board-figure" data-board-figure=format!("{id}-{index}") on:submit=move |event| { event.prevent_default(); enter(); }>
                <input type="text" node_ref=label data-figure="label" placeholder="Label" aria-label=format!("Label, {}", name.to_lowercase()) prop:value=own_label />
                <input type="text" node_ref=formula data-figure="formula" placeholder=if new { example } else { "" } aria-label=format!("Formula, {}", name.to_lowercase())
                    spellcheck="false" autocomplete="off" prop:value=own_formula />
                <button type="submit" data-figure="set">{if new { "Add" } else { "Set" }}</button>
                {column.then(|| view! {
                    <button type="button" data-figure="column" title="Write this formula in a new column of the table, so that Excel shows it too"
                        on:click=move |_| told(session, to_column(session, state, reading, index))>"To table"</button>
                })}
                {(!new).then(|| view! {
                    <button type="button" data-figure="remove" aria-label="Remove" title="Remove"
                        on:click=move |_| told(session, change(session, state, reading, place, index, String::new(), String::new()))>"×"</button>
                })}
            </form>
        }
    };
    view! {
        <fieldset><legend>{name}</legend>
            <p>{note}{move || taken().then_some(" This workbook also has a name Lane; here it means the lane.")}</p>
            {move || {
                let held = held.get();
                let (count, room) = (held.len(), held.len() < MOST);
                let all = held.clone();
                let own = held.into_iter().enumerate().map(|(index, figure)| row(index, Some(figure))).collect_view();
                view! { {own}{room.then(|| row(count, None))}{move || (room && open.get()).then(|| offers(session, state, reading, place, all.clone()))} }
            }}
        </fieldset>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    fn jobs(kind: Kind) -> Source {
        Source {
            name: "Jobs".into(), kind, sheet: "'Work'!".into(), area: Area(Key(0, 1, 1, 1), Key(0, 1, 9, 3)), headers: 1, totals: 0,
            columns: ["Job", "Hours booked", "Cost [R]"].map(str::to_owned).to_vec(), calculated: Vec::new(),
        }
    }

    #[test]
    fn a_card_reads_its_own_row_in_every_kind_of_list() {
        let own = |kind, text: &str| rows_own(text, Some(&jobs(kind)));
        assert_eq!(own(Kind::Table, "=SUMIFS(Hours[Hours],Hours[Job],[@Job])").unwrap(), "=SUMIFS(Hours[Hours],Hours[Job],INDEX(Jobs[Job],board_row_))");
        assert_eq!(own(Kind::Plain, "=[@Job]").unwrap(), "=INDEX('Work'!$A$2:$A$9,board_row_)");
        assert_eq!(own(Kind::Named, "=[@Job]").unwrap(), "=INDEX(INDEX(DROP(Jobs,1),0,1),board_row_)");
        assert_eq!(own(Kind::Table, "=jobs[@[Hours booked]]*2").unwrap(), "=INDEX(Jobs[Hours booked],board_row_)*2");
        assert_eq!(own(Kind::Table, "=[@[Cost '[R']]]").unwrap(), "=INDEX(Jobs[Cost '[R']],board_row_)");
        assert_eq!(own(Kind::Table, "=\"[@Job]\"&'[@Job]'!A1").unwrap(), "=\"[@Job]\"&'[@Job]'!A1", "a text and a worksheet's name are left");
        for (text, reason) in [
            ("=[@Nothing]", "Jobs has no column Nothing."), ("=Hours[@Job]", "Hours[@Job] is a row of Hours, and the card is a row of Jobs."),
            ("=Jobs[[#This Row],[Job]]", "Write [@Column] for a value of the card's own row."), ("=SUM([@[Job]:[Hours booked]])", "[@[Job]:[Hours booked]] is more than one column. Write one column for each [@Column]."),
            ("=Jobs[Job", "A bracket in the formula is not closed."),
        ] {
            assert_eq!(own(Kind::Table, text).unwrap_err(), reason);
        }
        assert!(rows_own("=[@Job]", None).unwrap_err().contains("has no card"));
    }

    #[test]
    fn references_stand_apart_from_the_rest_of_a_formula() {
        let sheets = [(Sheet(0, 1), "Work".to_owned()), (Sheet(1, 1), "My plan".to_owned())];
        let at = Key(0, 1, 2, 1);
        let addresses = |text: &str| {
            let made = pieces(text, at, &sheets, &Known::default());
            let figure = Figure { label: String::new(), formula: made.clone() };
            (figure.text(), made.iter().filter(|piece| matches!(piece, Piece::Stands { .. })).count())
        };
        assert_eq!(addresses("=SUM('my plan'!$B$2:B9)+c4*2"), ("=SUM('My plan'!B2:B9)+Work!C4*2".into(), 2));
        assert_eq!(addresses("=\"A1\"&Target"), ("=\"A1\"&Target".into(), 0));
        assert_eq!(addresses("=SUM(Work!B:B)"), ("=SUM(Work!B:B)".into(), 1));
    }

    #[test]
    fn a_sum_of_money_is_money_and_a_count_or_a_share_is_not() {
        for (formula, keeps) in [
            ("=SUM(Jobs[Value])", true), ("=[@Value]-SUMIFS(Invoices[Amount],Invoices[Job],[@Job])", true), ("=MAX(0,Target-Income)", true),
            ("=XLOOKUP(Lane,Stages[Stage],Stages[Expected])", true), ("=SUM(Jobs[Value])/Target", false), ("=COUNTIFS(Jobs[Value],\">5\")", false), ("=SUM(A1:A3)*40%", false), ("=Target", true),
        ] {
            assert_eq!(keeps_format(formula), keeps, "{formula}");
        }
        assert_eq!(rows(r#"{"a;b","1";"c","2"}"#), [["a;b", "1"], ["c", "2"]]);
        assert_eq!(rows("#DIV/0!"), [["#DIV/0!"]]);
    }
}

#[cfg(test)]
#[path = "reviewed_tags.rs"]
mod reviewed_tags;
#[cfg(test)]
#[path = "reviewed_column.rs"]
mod reviewed_column;

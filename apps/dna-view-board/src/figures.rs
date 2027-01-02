//! What a board shows of the rest of the workbook: cells, ranges and formulas above the lanes, in the head of each lane
//! and in the head of each card. The engine works them out, and the board's document keeps the formulas.
//!
//! On a card `[@Job]` is the card's own row, as in a formula of a table, also for a list that is no table. On a lane
//! `Lane` is the lane's value. References to cells and tables stand on anchors, so that they go where the cells go.

use crate::model::{self, Source, constant, quoted};
use crate::reading::Reading;
use crate::sources::{Asked, BUDGET, Known};
use crate::state::State;
use calc_skin::address::{column_letters, quoted_sheet};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{AnchorId, Interest, SourceRef, TablePart, query};
use dna_formula_ui::editor::draft_grid_references;
use dna_kit::changes::told;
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Figure {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub formula: Vec<Piece>,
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
    cards: Vec<Figure>,
}

impl Figures {
    pub(crate) fn is_empty(&self) -> bool {
        self.head.is_empty() && self.lanes.is_empty() && self.cards.is_empty()
    }

    pub(crate) fn of(&self, at: At) -> &[Figure] {
        match at { At::Head => &self.head, At::Lane => &self.lanes, At::Card => &self.cards }
    }

    pub(crate) fn of_mut(&mut self, at: At) -> &mut Vec<Figure> {
        match at { At::Head => &mut self.head, At::Lane => &mut self.lanes, At::Card => &mut self.cards }
    }

    fn pieces(&mut self) -> impl Iterator<Item = &mut Piece> {
        [&mut self.head, &mut self.lanes, &mut self.cards].into_iter().flatten().flat_map(|figure| &mut figure.formula)
    }

    /// Gives each new reference its anchor.
    pub(crate) fn bind(&mut self, mut to: impl FnMut(SourceRef) -> Result<AnchorId, String>) -> Result<(), String> {
        for piece in self.pieces() {
            if let Piece::Stands { anchor: anchor @ None, source, .. } = piece && let Some(source) = source.take() {
                *anchor = Some(to(source)?);
            }
        }
        Ok(())
    }

    /// A reference whose cells were deleted reads no others that came in their place.
    pub(crate) fn lose(&mut self, gone: impl Fn(AnchorId) -> bool) {
        for piece in self.pieces() {
            if let Piece::Stands { anchor: Some(anchor), address, .. } = piece && gone(*anchor) {
                *address = "#REF!".into();
            }
        }
    }
}

/// An address as it is written in a formula, with whole columns and rows by their letters or numbers.
fn address(sheet: &str, Area(first, last): Area, spill: bool) -> String {
    let (a, b) = ((column_letters(first.3), first.2), (column_letters(last.3), last.2));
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
            (address(name, area, spill), source)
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

fn sheets(session: Session) -> Vec<(Sheet, String)> {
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
            let answer = asked.at(format.map(|format| (at, each(&formula, &format, if place == At::Card { ROW } else { "Lane" }, &keys))));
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
    let lanes = asking(session, state, reading, At::Lane, move || {
        reading.drawn.with(|drawn| drawn.as_ref().map(|drawn| {
            drawn.lanes.iter().filter(|lane| lane.open() && lane.entry.encode_utf16().count() < model::LONG_TEXT)
                .map(|lane| (lane.entry.clone(), constant(&lane.entry))).collect()
        })).unwrap_or_default()
    });
    let cards = asking(session, state, reading, At::Card, move || {
        reading.drawn.with(|drawn| drawn.as_ref().and_then(|drawn| {
            let first = drawn.source.body()?.0.2;
            Some(drawn.cards.keys().map(|row| (row.to_string(), (row - first + 1).to_string())).collect())
        })).unwrap_or_default()
    });
    Shown { lanes, cards }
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
    let value = Memo::new(move |before: Option<&(String, Result<Vec<Vec<String>>, String>)>| {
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
                    let text = |row, column| read.body.cells.iter().find(|cell| (cell.at.2, cell.at.3) == (row, column)).map(|cell| cell.text.clone()).unwrap_or_default();
                    answer(Ok((first.2..=last.2.min(first.2 + ROWS)).map(|row| (first.3..=last.3.min(first.3 + COLUMNS - 1)).map(|column| text(row, column)).collect()).collect()))
                }
                Live::Refused(reason) => answer(Err(dna_kit::refusal_text(reason))),
                _ => held(),
            };
        }
        match asked {
            Live::Ready(literal) => answer(Ok(rows(&literal))),
            Live::Refused(reason) => answer(Err(dna_kit::refusal_text(reason))),
            _ => held(),
        }
    });
    move || {
        let (label, shown) = value.get();
        let name = (!label.is_empty()).then(|| view! { <small>{label}</small> });
        let body = match shown {
            Err(reason) => view! { <b class="dna-board-refused" title=reason.clone()>"Not shown"</b><small>{reason}</small> }.into_any(),
            Ok(rows) if rows.len() == 1 && rows[0].len() == 1 => view! { <b>{rows[0][0].clone()}</b> }.into_any(),
            Ok(mut rows) => {
                let more = rows.len() > ROWS as usize;
                rows.truncate(ROWS as usize);
                view! {
                    <div><table><tbody>{rows.into_iter().map(|row| view! { <tr>{row.into_iter().map(|text| {
                        let number = text.chars().any(|mark| mark.is_ascii_digit()) && !text.chars().any(|mark| mark.is_lowercase());
                        view! { <td class:dna-board-number=number>{text}</td> }
                    }).collect_view()}</tr> }).collect_view()}</tbody></table></div>
                    {more.then(|| view! { <small>{format!("The first {ROWS} rows")}</small> })}
                }.into_any()
            }
        };
        view! { <section data-board-top=index.to_string()>{name}{body}</section> }
    }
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

const PLACES: [(At, &str, &str, &str, &str); 3] = [
    (At::Head, "head", "Above the lanes", "Cells, a name or a formula.", "=Overview!A1:B4"),
    (At::Lane, "lane", "On each lane", "Lane stands for the lane's value.", "=SUMIFS(Budget[Amount],Budget[Stage],Lane)"),
    (At::Card, "card", "On each card", "[@Column] is the card's own row.", "=SUMIFS(Hours[Hours],Hours[Job],[@Job])"),
];

/// Where the person chooses what the board shows of the workbook.
pub(crate) fn menu(session: Session, state: State, reading: Reading) -> impl IntoView {
    view! {
        <details class="dna-board-card-menu dna-board-figure-menu" data-board="figure-menu">
            <summary title="Cells and formulas of the workbook on this board">"Figures"</summary>
            <div on:keydown=|event| event.stop_propagation()>
                {PLACES.map(|(place, id, name, note, example)| section(session, state, reading, place, id, name, note, example)).into_iter().collect_view()}
            </div>
        </details>
    }
}

#[allow(clippy::too_many_arguments)]
fn section(session: Session, state: State, reading: Reading, place: At, id: &'static str, name: &'static str, note: &'static str, example: &'static str) -> impl IntoView {
    let held = Memo::new(move |_| setting(state, reading).map(|(_, figures)| figures.of(place).to_vec()).unwrap_or_default());
    // The workbook's own name Lane is another thing than the lane.
    let taken = move || place == At::Lane && reading.lists.with(|lists| lists.as_ref().is_some_and(|lists| {
        lists.known.names.iter().any(|(name, ..)| name.eq_ignore_ascii_case("Lane"))
    }));
    let row = move |index: usize, figure: Option<Figure>| {
        let (label, formula) = (NodeRef::<leptos::html::Input>::new(), NodeRef::<leptos::html::Input>::new());
        let new = figure.is_none();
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
                let own = held.into_iter().enumerate().map(|(index, figure)| row(index, Some(figure))).collect_view();
                view! { {own}{room.then(|| row(count, None))} }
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

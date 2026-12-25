//! Records that name cells and that the conversion doesn't carry (sparklines, the conditions of 2010, sort orders,
//! ignored errors, watched cells), after rows or columns were inserted or deleted.
//!
//! A future record says in its header which cells it names (FRTHeader, MS-XLSB 2.5.61), for a program that doesn't know
//! the record to do just this.

use super::super::formula::{Origin, SupBook, print_marked};
use super::super::parts::Shared;
use super::super::write::{Span, spans};
use super::formulas::{clear, offset};
use super::sections::Area;
use super::{Body, Written};

/// Where cells of the opened file are now.
#[derive(Clone, Copy)]
pub(crate) struct Moves<'a> {
    /// Where an area of the sheet of that name is; `None` when it was deleted.
    pub(crate) area: &'a dyn Fn(&str, Area) -> Option<Area>,
    /// Whether any cell of the sheet moved.
    pub(crate) any: &'a dyn Fn(&str) -> bool,
}

const BEGIN_FUTURE: u16 = 35;
const END_FUTURE: u16 = 36;
const BEGIN_VIEWS: u16 = 422;
const VIEW: u16 = 423;
const END_VIEWS: u16 = 425;
const PANE: u16 = 151;
const BEGIN_FILTER: u16 = 161;
const BEGIN_ROW_BREAKS: u16 = 392;
const BEGIN_COLUMN_BREAKS: u16 = 394;
const CONSOLIDATION: u16 = 495;
const SCENARIOS: u16 = 500;
const SMART_TAGS: u16 = 594;
const PUBLISHED: u16 = 554;
const BEGIN_SORT: u16 = 530;
const END_SORT: u16 = 531;
const BEGIN_SORT_CONDITION: u16 = 532;
const END_SORT_CONDITION: u16 = 533;
const BEGIN_WATCHES: u16 = 605;
const END_WATCHES: u16 = 606;
const WATCH: u16 = 607;
const BEGIN_IGNORED: u16 = 648;
const IGNORED: u16 = 649;
const END_IGNORED: u16 = 650;
const BEGIN_SPARKLINES: u16 = 1041;
const END_SPARKLINES: u16 = 1042;
const SPARKLINE: u16 = 1043;
const BEGIN_CONDITIONS: u16 = 1046;
const END_CONDITIONS: u16 = 1047;
const BEGIN_RULE: u16 = 1048;
const CONDITION_VALUE: u16 = 1050;
const VALIDATION: u16 = 1053;
const BEGIN_VALIDATIONS: u16 = 1054;
const END_VALIDATIONS: u16 = 1154;
const BEGIN_SPARKLINE_LIST: u16 = 1056;
const END_SPARKLINE_LIST: u16 = 1057;
const BEGIN_GROUPS: u16 = 1058;
const END_GROUPS: u16 = 1059;
const BEGIN_SORT_CONDITION_14: u16 = 1152;
const END_SORT_CONDITION_14: u16 = 1153;

/// What a list holds; without any, it goes.
const LISTS: [(u16, u16, u16); 6] = [
    (BEGIN_WATCHES, END_WATCHES, WATCH),
    (BEGIN_IGNORED, END_IGNORED, IGNORED),
    (BEGIN_SPARKLINE_LIST, END_SPARKLINE_LIST, SPARKLINE),
    (BEGIN_SPARKLINES, END_SPARKLINES, SPARKLINE),
    (BEGIN_GROUPS, END_GROUPS, BEGIN_SPARKLINES),
    (BEGIN_VALIDATIONS, END_VALIDATIONS, VALIDATION),
];

pub(super) struct Records<'a> {
    pub(super) moves: Moves<'a>,
    /// The sheet the part's cells are on, by its name now, and its tab.
    pub(super) sheet: &'a str,
    pub(super) tab: Option<u32>,
    pub(super) shared: &'a Shared,
}

fn word(body: &[u8], at: usize) -> Written<u32> {
    Ok(u32::from_le_bytes(body.get(at..at + 4).ok_or("a short record")?.try_into().expect("four bytes")))
}

fn area_at(body: &[u8], at: usize) -> Written<Area> {
    Ok(Area { rows: (word(body, at)?, word(body, at + 4)?), columns: (word(body, at + 8)?, word(body, at + 12)?) })
}

fn put_area(body: &mut [u8], at: usize, area: Area) {
    let mut bytes = Body::default();
    area.put(&mut bytes);
    body[at..at + 16].copy_from_slice(&bytes.0);
}

/// Where the parts of a future record's header are.
struct Header {
    /// Each area, and the sets they are in: where the count is, and the areas' starts.
    sets: Vec<(Option<usize>, Vec<usize>)>,
    /// Each formula: its tokens and their extra data.
    formulas: Vec<(std::ops::Range<usize>, std::ops::Range<usize>)>,
}

impl Header {
    fn read(body: &[u8]) -> Written<Header> {
        let flags = word(body, 0)?;
        let mut at = 4;
        let mut out = Header { sets: Vec::new(), formulas: Vec::new() };
        if flags & 1 != 0 {
            let count = word(body, at)?;
            at += 4;
            for _ in 0..count {
                area_at(body, at + 4)?;
                out.sets.push((None, vec![at + 4]));
                at += 20;
            }
        }
        if flags & 2 != 0 {
            let count = word(body, at)?;
            at += 4;
            for _ in 0..count {
                let areas = word(body, at + 4)?;
                let mut starts = Vec::new();
                for index in 0..areas as usize {
                    area_at(body, at + 8 + index * 16)?;
                    starts.push(at + 8 + index * 16);
                }
                out.sets.push((Some(at + 4), starts));
                at += 8 + areas as usize * 16;
            }
        }
        if flags & 4 != 0 {
            let count = word(body, at)?;
            at += 4;
            for _ in 0..count {
                let (tokens, extra) = (word(body, at + 4)? as usize, word(body, at + 8)? as usize);
                let start = at + 12;
                let end = start + tokens + extra;
                body.get(start..end).ok_or("a short record")?;
                out.formulas.push((start..start + tokens, start + tokens..end));
                at = end;
            }
        }
        Ok(out)
    }
}

impl Records<'_> {
    fn moved(&self, area: Area) -> Option<Area> {
        (self.moves.area)(self.sheet, area)
    }

    /// The part with its records on the cells they are on now.
    pub(super) fn rewrite(&self, part: Vec<u8>) -> Written<Vec<u8>> {
        let spans = spans(&part)?;
        let own_moves = (self.moves.any)(self.sheet);
        let mut out: Vec<Option<(u16, Vec<u8>)>> = Vec::with_capacity(spans.len());
        let (mut changed, mut dropped, mut skip, mut future) = (false, false, None, false);
        let mut views = false;
        let mut anchor = (Origin::default(), Origin::default());
        for span in &spans {
            if let Some(end) = skip {
                if span.kind == end {
                    skip = None;
                }
                out.push(None);
                continue;
            }
            future = span.kind == BEGIN_FUTURE || future && span.kind != END_FUTURE;
            let body = &part[span.body..span.end];
            views = span.kind == BEGIN_VIEWS || views && span.kind != END_VIEWS;
            let moved = if views && own_moves { self.view(span.kind, body)? } else { None };
            match moved.map_or_else(|| self.record(span, body, future, own_moves, &mut anchor), Ok)? {
                Moved::Same => out.push(Some((span.kind, body.to_vec()))),
                Moved::To(body) => {
                    changed = true;
                    out.push(Some((span.kind, body)));
                }
                Moved::Gone(end) => {
                    (changed, dropped) = (true, true);
                    skip = end;
                    out.push(None);
                }
            }
        }
        if !changed {
            return Ok(part);
        }
        if dropped {
            empty_lists(&mut out);
        }
        let mut bytes = Vec::with_capacity(part.len());
        for (span, record) in spans.iter().zip(out) {
            match record {
                Some((_, body)) if body == part[span.body..span.end] => bytes.extend_from_slice(&part[span.start..span.end]),
                Some((kind, body)) => bytes.extend(Body(body).record(kind)),
                None => {}
            }
        }
        Ok(bytes)
    }

    fn record(&self, span: &Span, body: &[u8], future: bool, own: bool, anchor: &mut (Origin, Origin)) -> Written<Moved> {
        let one = |at: usize, end: Option<u16>| -> Written<Moved> {
            let area = area_at(body, at)?;
            Ok(match self.moved(area) {
                None => Moved::Gone(end),
                Some(now) if now == area => Moved::Same,
                Some(now) => {
                    let mut body = body.to_vec();
                    put_area(&mut body, at, now);
                    Moved::To(body)
                }
            })
        };
        match span.kind {
            CONSOLIDATION if own => Err("moved cells beside a consolidation".to_owned()),
            SCENARIOS if own => Err("moved cells beside scenarios".to_owned()),
            SMART_TAGS if own => Err("moved cells beside smart tags".to_owned()),
            PUBLISHED if own => Err("moved cells beside published items".to_owned()),
            BEGIN_SORT => one(2, Some(END_SORT)),
            BEGIN_SORT_CONDITION => one(2, Some(END_SORT_CONDITION)),
            BEGIN_SORT_CONDITION_14 => match Header::read(body)? {
                header if header.sets.is_empty() && !own => Ok(Moved::Same),
                header if header.sets.is_empty() => Err("moved cells beside a sort by the icons of 2010".to_owned()),
                _ => self.future(span.kind, body, anchor),
            },
            WATCH => {
                let at = (word(body, 0)?, word(body, 4)?);
                let cell = Area { rows: (at.0, at.0), columns: (at.1, at.1) };
                Ok(match self.moved(cell) {
                    None => Moved::Gone(None),
                    Some(now) if now == cell => Moved::Same,
                    Some(now) => {
                        let mut body = body.to_vec();
                        body[..4].copy_from_slice(&now.rows.0.to_le_bytes());
                        body[4..8].copy_from_slice(&now.columns.0.to_le_bytes());
                        Moved::To(body)
                    }
                })
            }
            IGNORED => {
                let mut held = body.to_vec();
                let count = word(body, 4)?;
                let starts = (0..count as usize).map(|index| 8 + index * 16).collect();
                self.set(&mut held, Some(4), starts).map(|any| Moved::of(any, body, held, None))
            }
            BEGIN_SPARKLINES | SPARKLINE | BEGIN_CONDITIONS | BEGIN_RULE | CONDITION_VALUE | VALIDATION => {
                self.future(span.kind, body, anchor)
            }
            BEGIN_FUTURE => Ok(Moved::Same),
            kind if future && body.len() >= 4 && matches!(word(body, 0)?, 1..=7 | 9..=15) => {
                Err(format!("moved cells beside a record {kind} that names some"))
            }
            _ => Ok(Moved::Same),
        }
    }

    /// What a custom view says of the sheet's cells: the first one it shows, as the sheet's own view does, and the
    /// range it filters. `None` for another record.
    fn view(&self, kind: u16, body: &[u8]) -> Written<Option<Moved>> {
        let cell = |row: u32, column: u32| Area { rows: (row, row), columns: (column, column) };
        // A deleted cell's place goes to the next one.
        let place = |row: u32, column: u32| -> (u32, u32) {
            let row = (row..=1_048_575).find_map(|row| self.moved(Area { columns: (0, 16_383), ..cell(row, 0) }));
            let column = (column..=16_383).find_map(|column| self.moved(Area { rows: (0, 1_048_575), ..cell(0, column) }));
            (row.map_or(0, |area| area.rows.0), column.map_or(0, |area| area.columns.0))
        };
        let mut held = body.to_vec();
        match kind {
            VIEW => {
                let area = area_at(body, 32)?;
                let at = place(area.rows.0, area.columns.0);
                put_area(&mut held, 32, cell(at.0, at.1));
            }
            PANE => {
                let at = place(word(body, 16)?, word(body, 20)?);
                held[16..20].copy_from_slice(&at.0.to_le_bytes());
                held[20..24].copy_from_slice(&at.1.to_le_bytes());
            }
            BEGIN_FILTER => {
                let area = area_at(body, 0)?;
                match self.moved(area) {
                    // Its criteria name their columns by their places in it.
                    Some(now) if now.columns.1 - now.columns.0 == area.columns.1 - area.columns.0 => put_area(&mut held, 0, now),
                    _ => return Err("other columns in the filter of a custom view".to_owned()),
                }
            }
            BEGIN_ROW_BREAKS | BEGIN_COLUMN_BREAKS => return Err("moved cells beside the page breaks of a custom view".to_owned()),
            _ => return Ok(None),
        }
        Ok(Some(Moved::of(true, body, held, None)))
    }

    /// Moves the areas at `starts`; those that are gone leave the set. Whether any is left.
    fn set(&self, body: &mut Vec<u8>, count: Option<usize>, starts: Vec<usize>) -> Written<bool> {
        let mut left = 0;
        for at in starts.into_iter().rev() {
            match self.moved(area_at(body, at)?) {
                Some(now) => {
                    put_area(body, at, now);
                    left += 1;
                }
                None => _ = body.drain(at..at + 16),
            }
        }
        if let Some(count) = count {
            body[count..count + 4].copy_from_slice(&(left as u32).to_le_bytes());
        }
        Ok(left > 0)
    }

    fn future(&self, kind: u16, body: &[u8], anchor: &mut (Origin, Origin)) -> Written<Moved> {
        let header = Header::read(body)?;
        let mut held = body.to_vec();
        // The areas' first cell, before and after, which relative references count from.
        if let Some(first) = header.sets.first().and_then(|set| set.1.first()) {
            let area = area_at(body, *first)?;
            let now = header.sets[0].1.iter().find_map(|at| self.moved(area_at(body, *at).ok()?)).map(|area| area.first());
            *anchor = (area.first(), now.unwrap_or_default());
        }
        for (tokens, extra) in header.formulas.iter().rev() {
            let moved = self.formula(&body[tokens.clone()], &body[extra.clone()], *anchor)?;
            held[tokens.clone()].copy_from_slice(&moved);
        }
        let mut any = true;
        for (count, starts) in header.sets.into_iter().rev() {
            any &= self.set(&mut held, count, starts)?;
        }
        let end = match kind {
            BEGIN_CONDITIONS => Some(END_CONDITIONS),
            BEGIN_SORT_CONDITION_14 => Some(END_SORT_CONDITION_14),
            _ => None,
        };
        Ok(Moved::of(any, body, held, end))
    }

    /// A formula's tokens with their references on the cells they are on now.
    fn formula(&self, tokens: &[u8], extra: &[u8], (from, to): (Origin, Origin)) -> Written<Vec<u8>> {
        let mut marks = Vec::new();
        let context = self.shared.context(self.tab);
        let read = print_marked(tokens, extra, &context, from, Some(&mut marks)).map_err(|error| error.0)?;
        read.map_err(|_| "a formula of a future record".to_owned())?;
        let mut out = tokens.to_vec();
        for at in marks {
            let base = tokens[at] & 0x1F | 0x20;
            let (skip, area) = match base {
                0x24 | 0x2C => (1, false),
                0x25 | 0x2D => (1, true),
                0x3A => (3, false),
                0x3B => (3, true),
                _ => continue,
            };
            let sheet = if skip == 3 {
                let xti = usize::from(u16::from_le_bytes([tokens[at + 1], tokens[at + 2]]));
                let xti = self.shared.xti.get(xti).ok_or("a formula of an unknown sheet")?;
                if !matches!(self.shared.supbooks.get(xti.supbook as usize), Some(SupBook::This)) || xti.first < 0 {
                    continue;
                }
                if xti.first != xti.last {
                    return Err("moved cells of several sheets in one reference".to_owned());
                }
                self.shared.sheet_names.get(xti.first as usize).ok_or("a formula of an unknown sheet")?.as_str()
            } else {
                self.sheet
            };
            let start = at + skip;
            let relative = matches!(base, 0x2C | 0x2D);
            // Where the rows and columns of its corners are.
            let corners = if area { vec![(start, start + 8), (start + 4, start + 10)] } else { vec![(start, start + 4)] };
            let corner = |(row, column): (usize, usize)| -> Written<(u32, u32)> {
                let word = u16::from_le_bytes([tokens[column], tokens[column + 1]]);
                let (mut row, mut at) = (self::word(tokens, row)?, u32::from(word & 0x3FFF));
                if relative && word & 0x8000 != 0 {
                    row = row.wrapping_add(from.row) & 0xF_FFFF;
                }
                if relative && word & 0x4000 != 0 {
                    at = at.wrapping_add(from.column) & 0x3FFF;
                }
                Ok((row, at))
            };
            let (first, last) = (corner(corners[0])?, corner(*corners.last().expect("a corner"))?);
            if first.0 > last.0 || first.1 > last.1 {
                return Err("a reference around the edge of the sheet".to_owned());
            }
            let Some(now) = (self.moves.area)(sheet, Area { rows: (first.0, last.0), columns: (first.1, last.1) }) else {
                clear(&mut out, at, area);
                continue;
            };
            let places = [(now.rows.0, now.columns.0), (now.rows.1, now.columns.1)];
            for ((row, column), place) in corners.into_iter().zip(places) {
                out[row..row + 4].copy_from_slice(&place.0.to_le_bytes());
                let word = u16::from_le_bytes([out[column], out[column + 1]]) & 0xC000 | place.1 as u16;
                out[column..column + 2].copy_from_slice(&word.to_le_bytes());
                if relative {
                    offset(&mut out, row, column, to).ok_or("a short formula")?;
                }
            }
        }
        Ok(out)
    }
}

enum Moved {
    Same,
    To(Vec<u8>),
    /// Its cells were deleted: the records up to this one go.
    Gone(Option<u16>),
}

impl Moved {
    fn of(any: bool, before: &[u8], after: Vec<u8>, end: Option<u16>) -> Moved {
        match any {
            false => Moved::Gone(end),
            true if before == after => Moved::Same,
            true => Moved::To(after),
        }
    }
}

/// Leaves out the lists that hold nothing any more, and counts what is left of the validations.
fn empty_lists(records: &mut [Option<(u16, Vec<u8>)>]) {
    let kind = |record: &Option<(u16, Vec<u8>)>| record.as_ref().map(|record| record.0);
    for (begin, end, item) in LISTS {
        let mut open = None;
        for at in 0..records.len() {
            let own = kind(&records[at]);
            if own == Some(begin) {
                open = Some(at);
            } else if own == Some(end)
                && let Some(start) = open.take()
            {
                let count = records[start..at].iter().filter(|record| kind(record) == Some(item)).count();
                if count == 0 {
                    records[start..=at].fill(None);
                } else if begin == BEGIN_VALIDATIONS
                    && let Some((_, body)) = &mut records[start]
                    && let Some(tail) = body.len().checked_sub(4)
                {
                    body[tail..].copy_from_slice(&(count as u32).to_le_bytes());
                }
            }
        }
    }
    let mut open = None;
    for at in 0..records.len() {
        match kind(&records[at]) {
            Some(BEGIN_FUTURE) => open = Some(at),
            Some(END_FUTURE) => {
                if let Some(start) = open.take()
                    && records[start + 1..at].iter().all(Option::is_none)
                {
                    records[start..=at].fill(None);
                }
            }
            _ => {}
        }
    }
}

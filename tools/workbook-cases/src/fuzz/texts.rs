//! What a step must make of the formula texts. The references of a text are found and moved here without the
//! engine's parser, so a text that every way of running a case gets wrong still shows, also where the wrong
//! reference happens to give the right value. A text it cannot be sure of is left out: one with a structured
//! reference, a span of sheets, or a reference already lost.
//!
//! The rules are Excel's as it was seen to follow them: a test asks them of every recorded answer of Excel.

use super::explain::Area;
use crate::scenario::{At, cell_name, parse_cell_ref, parse_range_ref};
use serde_json::Value;
use std::collections::BTreeMap;

/// The formulas of a workbook, sheet by sheet.
pub(crate) type Texts = Vec<(String, BTreeMap<At, String>)>;

const LAST: At = (1_048_576, 16_384);

/// A row or a column of a reference, and whether a dollar sign holds it.
type Line = (u32, bool);

/// One corner; a whole row has no column, a whole column no row.
type Corner = (Option<Line>, Option<Line>);

#[derive(Clone, Debug, PartialEq)]
enum Part {
    /// Everything between the references, in capitals; texts in quotes as they are.
    Other(String),
    /// A name or the like, in capitals.
    Word(String),
    Reference {
        /// The sheet written before it, in capitals and without quotes.
        sheet: Option<String>,
        first: Corner,
        last: Option<Corner>,
    },
}

fn corner(word: &str) -> Option<Corner> {
    let mut rest = word;
    let mut dollar = || {
        let held = rest.strip_prefix('$');
        rest = held.unwrap_or(rest);
        held.is_some()
    };
    let held = dollar();
    let letters = rest.chars().take_while(char::is_ascii_alphabetic).count();
    if letters == 0 {
        let row: u32 = rest.parse().ok()?;
        let whole = rest.bytes().all(|b| b.is_ascii_digit()) && (1..=LAST.0).contains(&row);
        return whole.then_some((Some((row, held)), None));
    }
    let column = (rest[..letters].bytes()).try_fold(0u32, |column, letter| {
        (column < 2_000).then(|| column * 26 + u32::from(letter.to_ascii_uppercase() - b'A') + 1)
    });
    let column = column.filter(|column| *column <= LAST.1)?;
    let mut rest = &rest[letters..];
    if rest.is_empty() {
        return Some((None, Some((column, held))));
    }
    let fixed = rest.starts_with('$');
    rest = rest.strip_prefix('$').unwrap_or(rest);
    let row = (rest.bytes().all(|b| b.is_ascii_digit())).then(|| rest.parse().ok())??;
    let within = (1..=LAST.0).contains(&row) && !rest.starts_with('0');
    within.then_some((Some((row, fixed)), Some((column, held))))
}

fn word_part(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '$' | '\\' | '?')
}

/// The parts of a formula, or `None` when it holds what is not read here.
fn parts(formula: &str) -> Option<Vec<Part>> {
    let text: Vec<char> = formula.chars().collect();
    let mut out: Vec<Part> = Vec::new();
    let mut sheet: Option<String> = None;
    let mut at = 0;
    fn other(out: &mut Vec<Part>, text: &str) {
        match out.last_mut() {
            Some(Part::Other(held)) => held.push_str(text),
            _ => out.push(Part::Other(text.to_owned())),
        }
    }
    let quoted = |from: usize| {
        let quote = text[from];
        let mut end = from + 1;
        loop {
            if *text.get(end)? == quote {
                if text.get(end + 1) != Some(&quote) {
                    return Some(end + 1);
                }
                end += 1;
            }
            end += 1;
        }
    };
    let word =
        |from: usize| -> String { text[from..].iter().take_while(|c| word_part(**c)).collect() };
    while at < text.len() {
        let c = text[at];
        if c == '"' {
            let end = quoted(at)?;
            other(&mut out, &text[at..end].iter().collect::<String>());
            at = end;
        } else if c == '\'' {
            let end = quoted(at)?;
            let name: String = text[at + 1..end - 1].iter().collect();
            if text.get(end) != Some(&'!') || name.contains([':', '[']) {
                return None;
            }
            sheet = Some(name.replace("''", "'").to_uppercase());
            at = end + 1;
        } else if c == '[' || c == ']' || c == '#' && text[at..].starts_with(&['#', 'R', 'E', 'F'])
        {
            return None;
        } else if word_part(c) {
            let held = word(at);
            let end = at + held.chars().count();
            let next = text.get(end);
            if next == Some(&'!') {
                sheet = Some(held.to_uppercase());
                at = end + 1;
                continue;
            }
            // `Data:S!A1` is a span of sheets.
            let after = (next == Some(&':'))
                .then(|| word(end + 1))
                .unwrap_or_default();
            let beyond = end + 1 + after.chars().count();
            if !after.is_empty() && text.get(beyond) == Some(&'!') {
                return None;
            }
            let first = corner(&held).filter(|_| next != Some(&'('));
            let last = corner(&after).filter(|_| text.get(beyond) != Some(&'('));
            let single = |corner: &Corner| corner.0.is_some() && corner.1.is_some();
            match (first, last) {
                (Some(first), Some(last))
                    if first.0.is_some() == last.0.is_some()
                        && first.1.is_some() == last.1.is_some() =>
                {
                    out.push(Part::Reference {
                        sheet: sheet.take(),
                        first,
                        last: Some(last),
                    });
                    at = beyond;
                }
                (Some(first), _) if single(&first) => {
                    out.push(Part::Reference {
                        sheet: sheet.take(),
                        first,
                        last: None,
                    });
                    at = end;
                }
                _ => {
                    // A name after a sheet is that sheet's own.
                    if sheet.take().is_some() {
                        return None;
                    }
                    out.push(Part::Word(held.to_uppercase()));
                    at = end;
                }
            }
        } else {
            if sheet.is_some() {
                return None;
            }
            other(&mut out, &c.to_uppercase().collect::<String>());
            at += 1;
        }
    }
    sheet.is_none().then_some(out)
}

/// Whether a formula holds a name, a table's among them.
fn names_something(formula: &str) -> bool {
    let read = parts(formula).unwrap_or_default();
    let called =
        |place: usize| matches!(read.get(place), Some(Part::Other(text)) if text.starts_with('('));
    (read.iter().enumerate()).any(|(place, part)| {
        matches!(part, Part::Word(word) if !called(place + 1) && !matches!(word.as_str(), "TRUE" | "FALSE"))
    })
}

/// The areas `formula` reads, each with the sheet written before it, or `None` when it names something whose cells
/// the text does not tell: a name, a table, a spill, `OFFSET` or `INDIRECT`.
pub(crate) fn areas_read(formula: &str) -> Option<Vec<(Option<String>, At, At)>> {
    let read = parts(formula)?;
    let line = |line: &Option<Line>, whole: u32| line.map_or(whole, |(line, _)| line);
    let mut areas = Vec::new();
    for (place, part) in read.iter().enumerate() {
        match part {
            // A colon outside a reference joins what a function gives.
            Part::Other(text) if text.contains(['#', ':']) => return None,
            Part::Other(_) => {}
            Part::Word(word) => {
                let called =
                    matches!(read.get(place + 1), Some(Part::Other(text)) if text.starts_with('('));
                // The range that SUMIF adds up is as large as the one it looks in, whatever its text says.
                let known = called
                    && !matches!(word.as_str(), "OFFSET" | "INDIRECT" | "SUMIF" | "AVERAGEIF")
                    || matches!(word.as_str(), "TRUE" | "FALSE")
                    || word.starts_with(|c: char| c.is_ascii_digit());
                if !known {
                    return None;
                }
            }
            Part::Reference { sheet, first, last } => {
                let last = last.as_ref().unwrap_or(first);
                let (rows, columns) = (
                    [line(&first.0, 1), line(&last.0, LAST.0)],
                    [line(&first.1, 1), line(&last.1, LAST.1)],
                );
                areas.push((
                    sheet.clone(),
                    (rows[0].min(rows[1]), columns[0].min(columns[1])),
                    (rows[0].max(rows[1]), columns[0].max(columns[1])),
                ));
            }
        }
    }
    Some(areas)
}

/// The parts as one text, to compare: capitals, no quotes around sheet names.
fn written(parts: &[Part]) -> String {
    let corner = |(row, column): &Corner| {
        let mut out = String::new();
        if let Some((column, held)) = column {
            let letters = cell_name((1, *column));
            out += if *held { "$" } else { "" };
            out += letters.trim_end_matches('1');
        }
        if let Some((row, held)) = row {
            out += if *held { "$" } else { "" };
            out += &row.to_string();
        }
        out
    };
    let mut out = String::new();
    for part in parts {
        match part {
            Part::Other(text) | Part::Word(text) => out += text,
            Part::Reference { sheet, first, last } => {
                if let Some(sheet) = sheet {
                    out += &sheet.replace('\'', "");
                    out += "!";
                }
                // Lost cells are written as the error.
                if *first == (None, None) {
                    out += "#REF!";
                    continue;
                }
                out += &corner(first);
                if let Some(last) = last {
                    out += ":";
                    out += &corner(last);
                }
            }
        }
    }
    out
}

/// A shown text as [`written`] writes one.
fn plain(formula: &str) -> String {
    let mut out = String::new();
    let mut within = false;
    for c in formula.chars() {
        within ^= c == '"';
        match c {
            '\'' if !within => {}
            c if within => out.push(c),
            c => out.extend(c.to_uppercase()),
        }
    }
    out
}

/// What is wrong in how a formula is written, whatever it computes.
fn badly_written(formula: &str, sheets: &Texts) -> Option<&'static str> {
    let text = plain(formula);
    // Quoted names were left as they are; what stands between quotes is no part of the formula.
    let outside: Vec<&str> = text.split('"').step_by(2).collect();
    for piece in &outside {
        for (end, _) in piece.match_indices('!') {
            let before = &piece[..end];
            let start = before
                .rfind(|c: char| !(word_part(c) || c == ':'))
                .map_or(0, |at| at + 1);
            if let Some((first, last)) = before[start..].split_once(':')
                && !first.is_empty()
                && first == last
                // A span typed with a sheet that is not there names another workbook's, if any.
                && sheets.iter().any(|(name, _)| name.eq_ignore_ascii_case(first))
            {
                return Some("a span of one sheet");
            }
        }
    }
    let read = parts(formula)?;
    for part in &read {
        let Part::Reference {
            first,
            last: Some(last),
            ..
        } = part
        else {
            continue;
        };
        let turned =
            |a: Option<Line>, b: Option<Line>| matches!((a, b), (Some(a), Some(b)) if a.0 > b.0);
        if turned(first.0, last.0) || turned(first.1, last.1) {
            return Some("a range from its last corner");
        }
    }
    None
}

/// How a step moves the references of formulas it does not enter.
enum Change<'a> {
    Nothing,
    /// Rows or columns from `first` on, `count` of them, come in or go.
    Lines {
        sheet: &'a str,
        rows: bool,
        insert: bool,
        first: u32,
        count: u32,
    },
    SheetName(&'a str, &'a str),
    SheetGone(&'a str),
    Name(&'a str, &'a str),
}

impl Change<'_> {
    fn line(&self, line: u32) -> Option<u32> {
        match self {
            Change::Lines {
                first,
                count,
                insert: true,
                ..
            } if line >= *first => Some(line + count),
            Change::Lines {
                first,
                count,
                insert: false,
                ..
            } if line >= first + count => Some(line - count),
            Change::Lines {
                first,
                insert: false,
                ..
            } if line >= *first => None,
            _ => Some(line),
        }
    }

    /// Both ends of a range; where they went, its nearest cells that are left.
    fn ends(&self, from: u32, to: u32) -> Option<(u32, u32)> {
        let first = match self {
            Change::Lines { first, .. } => *first,
            _ => return Some((from, to)),
        };
        let low = self.line(from).unwrap_or(first);
        let high = self.line(to).unwrap_or(first - 1);
        (low <= high).then_some((low, high))
    }

    /// The text a formula on the sheet `own` has after the step.
    fn made(&self, own: &str, formula: &str) -> Option<String> {
        let mut read = parts(formula)?;
        // A table or a sheet's own name goes with its sheet.
        let called = |after: Option<&Part>| matches!(after, Some(Part::Other(text)) if text.starts_with('('));
        let named = (read.iter().enumerate()).any(|(place, part)| {
            matches!(part, Part::Word(word) if !word.starts_with(|c: char| c.is_ascii_digit()) && word != "TRUE" && word != "FALSE")
                && !called(read.get(place + 1))
        });
        if named && matches!(self, Change::SheetGone(_)) {
            return None;
        }
        for part in &mut read {
            match (part, self) {
                (Part::Word(word), Change::Name(from, to)) if *word == from.to_uppercase() => {
                    *word = to.to_uppercase();
                }
                (
                    Part::Reference {
                        sheet: Some(sheet), ..
                    },
                    Change::SheetName(from, to),
                ) if *sheet == from.to_uppercase() => {
                    *sheet = to.to_uppercase();
                }
                (
                    Part::Reference {
                        sheet: Some(sheet), ..
                    },
                    Change::SheetGone(name),
                ) if *sheet == name.to_uppercase() => {
                    "#REF".clone_into(sheet);
                }
                (
                    Part::Reference { sheet, first, last },
                    Change::Lines {
                        sheet: on, rows, ..
                    },
                ) if sheet.as_deref().unwrap_or(&own.to_uppercase()) == on.to_uppercase() => {
                    fn along(corner: &mut Corner, rows: bool) -> Option<&mut Line> {
                        if rows {
                            corner.0.as_mut()
                        } else {
                            corner.1.as_mut()
                        }
                    }
                    let mut last = last.as_mut();
                    let from = along(first, *rows).map(|line| line.0);
                    let to = last
                        .as_mut()
                        .and_then(|last| along(last, *rows))
                        .map(|line| line.0);
                    let Some(from) = from else { continue };
                    let to = to.unwrap_or(from);
                    // The rule for a range that runs to the sheet's edge is its own.
                    if to == if *rows { LAST.0 } else { LAST.1 } {
                        return None;
                    }
                    match self.ends(from, to) {
                        Some((low, high)) => {
                            along(first, *rows)?.0 = low;
                            if let Some(last) = last {
                                along(last, *rows)?.0 = high;
                            }
                        }
                        None => *first = (None, None),
                    }
                }
                _ => {}
            }
        }
        Some(written(&read))
    }

    fn moved(&self, sheet: &str, at: At) -> Option<At> {
        match self {
            Change::Lines {
                sheet: on, rows, ..
            } if on.eq_ignore_ascii_case(sheet) => Some(if *rows {
                (self.line(at.0)?, at.1)
            } else {
                (at.0, self.line(at.1)?)
            }),
            _ => Some(at),
        }
    }
}

/// The parts of `formula` copied so many rows down and columns right.
fn copied(formula: &str, down: i64, right: i64) -> Option<Vec<Part>> {
    let mut read = parts(formula)?;
    for part in &mut read {
        let Part::Reference { first, last, .. } = part else {
            continue;
        };
        let shift = |line: &mut Line, by: i64, edge: u32| {
            if !line.1 {
                let to = i64::from(line.0) + by;
                // Beyond the edge Excel goes on from the other side.
                if !(1..=i64::from(edge)).contains(&to) {
                    return None;
                }
                line.0 = to as u32;
            }
            Some(())
        };
        for corner in std::iter::once(&mut *first).chain(last.as_mut()) {
            if let Some(row) = &mut corner.0 {
                shift(row, down, LAST.0)?;
            }
            if let Some(column) = &mut corner.1 {
                shift(column, right, LAST.1)?;
            }
        }
        // A range is written from its first corner, each line with its own dollar sign.
        if let Some(last) = last {
            if first.0.map(|line| line.0) > last.0.map(|line| line.0) {
                std::mem::swap(&mut first.0, &mut last.0);
            }
            if first.1.map(|line| line.0) > last.1.map(|line| line.0) {
                std::mem::swap(&mut first.1, &mut last.1);
            }
        }
    }
    Some(read)
}

/// Whether `now` is the text of `parts`, a copy so many rows down and columns right. `A1:A1048576` shows as `A:A`, but
/// a copy to another row makes it an error, and `1:1` is the same across columns. The text does not tell which was
/// entered, so there the error is right too.
fn reads_as(now: &str, parts: &[Part], down: i64, right: i64) -> bool {
    let Some((part, rest)) = parts.split_first() else {
        return now.is_empty();
    };
    let follows = |part: &Part| {
        let text = written(std::slice::from_ref(part));
        now.strip_prefix(text.as_str()).is_some_and(|now| reads_as(now, rest, down, right))
    };
    if follows(part) {
        return true;
    }
    match part {
        Part::Reference { sheet, first: (row, column), last: Some(_) }
            if (row.is_none() && down != 0) || (column.is_none() && right != 0) =>
        {
            follows(&Part::Reference { sheet: sheet.clone(), first: (None, None), last: None })
        }
        _ => false,
    }
}

/// `formula` of the sheet `own` after the tables of `grown` got rows at their end: a range over all data rows in some of
/// a table's columns, with its header or without, reaches the new ones too (Excel 16.0.20625, table-follow.tsv).
fn reaching(formula: &str, own: usize, texts: &Texts, grown: &[(Area, u32)]) -> Option<String> {
    if grown.is_empty() {
        return None;
    }
    let mut read = parts(formula)?;
    for part in &mut read {
        let Part::Reference { sheet, first: (Some(top), Some(left)), last: Some((Some(bottom), Some(right))) } = part else { continue };
        let at = match sheet {
            Some(name) => texts.iter().position(|(held, _)| held.eq_ignore_ascii_case(name)),
            None => Some(own),
        };
        for (data, last) in grown.iter().filter(|(data, _)| Some(data.sheet) == at) {
            let columns = data.first.1..=data.last.1;
            if bottom.0 == data.last.0
                && (top.0 == data.first.0 || top.0 + 1 == data.first.0)
                && columns.contains(&left.0)
                && columns.contains(&right.0)
            {
                bottom.0 = *last;
            }
        }
    }
    Some(written(&read))
}

/// The first formula whose text is not what `step` makes of it, or is not written as Excel writes any, with how many
/// were judged. `fixed` are the cells of array formulas and data tables before the step, `grown` the data rows of the
/// tables that an entry gave more rows, with their last row now, `rejected` the rows, by sheet, that a filter hides
/// before the step.
pub(crate) fn miswritten(
    step: &[Value],
    before: &Texts,
    after: &Texts,
    fixed: &[Area],
    grown: &[(Area, u32)],
    rejected: &[(usize, u32)],
) -> (usize, Option<(String, String)>) {
    let mut judged = 0;
    for (name, cells) in after {
        for (at, formula) in cells {
            judged += 1;
            if let Some(what) = badly_written(formula, after) {
                let detail = format!("{name}!{} shows {formula}", cell_name(*at));
                return (judged, Some((what.to_owned(), detail)));
            }
        }
    }
    let text = |place: usize| step.get(place).and_then(Value::as_str).unwrap_or_default();
    let number = |place: usize| step.get(place).and_then(Value::as_u64).unwrap_or(0) as u32;
    let sheet_at = |texts: &Texts, name: &str| {
        texts
            .iter()
            .position(|(held, _)| held.eq_ignore_ascii_case(name))
    };
    let area = |place: usize| {
        let (name, first, last) = match parse_range_ref(text(place)) {
            Ok(range) => (range.sheet, range.first, range.last),
            Err(_) => {
                let cell = parse_cell_ref(text(place)).ok()?;
                (cell.sheet, cell.at, cell.at)
            }
        };
        Some(Area {
            sheet: sheet_at(before, &name)?,
            first,
            last,
        })
    };
    // The cells the step puts something in, and where their formulas come from.
    let mut entered: Option<Area> = None;
    let mut source: Option<Area> = None;
    let change = match text(0) {
        op @ ("insert-rows" | "delete-rows" | "insert-cols" | "delete-cols") => Change::Lines {
            sheet: text(1),
            rows: op.ends_with("rows"),
            insert: op.starts_with("insert"),
            first: number(2),
            count: number(3),
        },
        "rename-sheet" => Change::SheetName(text(1), text(2)),
        "delete-sheet" if sheet_at(before, text(1)).is_some() => Change::SheetGone(text(1)),
        "rename-name" => Change::Name(text(1), text(2)),
        op @ ("set" | "type" | "formula" | "enter" | "clear" | "fill-down" | "fill-right"
        | "copy") => {
            entered = area(if op == "copy" { 2 } else { 1 });
            source = match op {
                "copy" => area(1),
                "fill-down" => entered.map(|area| Area {
                    last: (area.first.0, area.last.1),
                    ..area
                }),
                "fill-right" => entered.map(|area| Area {
                    last: (area.last.0, area.first.1),
                    ..area
                }),
                _ => None,
            };
            if entered.is_none() {
                return (judged, None);
            }
            Change::Nothing
        }
        "calculate" | "calculate-full" | "calculate-rebuild" | "calculate-sheet"
        | "calculate-range" | "calc-mode" | "merge" | "number-format" | "hide-rows"
        | "show-rows" | "move-sheet" | "add-sheet" => Change::Nothing,
        _ => return (judged, None),
    };
    let renamed = |name: &str| match change {
        Change::SheetName(from, to) if from.eq_ignore_ascii_case(name) => to.to_owned(),
        _ => name.to_owned(),
    };
    let is_fixed = |sheet: usize, at: At| {
        fixed
            .iter()
            .any(|area| area.sheet == sheet && area.holds(at))
    };
    for (index, (name, cells)) in before.iter().enumerate() {
        let Some(now) = sheet_at(after, &renamed(name)) else {
            continue;
        };
        let now = &after[now].1;
        for (at, formula) in cells {
            // A merge empties cells, and what is entered over a cell takes its formula away.
            if entered.is_some_and(|area| {
                area.sheet == index && {
                    let size =
                        source.map_or(0, |source| source.rows().max(source.columns()) as u32);
                    let wide = (
                        area.last.0.max(area.first.0 + size),
                        area.last.1.max(area.first.1 + size),
                    );
                    Area { last: wide, ..area }.holds(*at)
                }
            }) || is_fixed(index, *at)
            {
                continue;
            }
            let Some(to) = change.moved(name, *at) else {
                continue;
            };
            let (Some(now), Some(wanted)) = (now.get(&to), change.made(name, formula)) else {
                continue;
            };
            // A table that loses all its rows is lost to a formula that names it.
            let lost = matches!(change, Change::Lines { insert: false, .. })
                && now.contains("#REF!")
                && names_something(formula);
            if lost {
                continue;
            }
            judged += 1;
            if plain(now) != wanted && reaching(formula, index, before, grown).as_ref() != Some(&plain(now)) {
                return (
                    judged,
                    Some((
                        "a formula did not follow".to_owned(),
                        format!(
                            "{name}!{} {formula} became {now}, not {wanted}",
                            cell_name(*at)
                        ),
                    )),
                );
            }
        }
    }
    let (Some(entered), Some(source)) = (entered, source) else {
        return (judged, None);
    };
    let (from, to) = (&before[source.sheet].1, &after[entered.sheet].1);
    let turned = (source.rows(), source.columns());
    // A fill leaves the rows alone that a filter hides, unless it hides them all. Down, it copies the first row that
    // shows; where only one does, that takes the row right above it, shown or not (Excel 16.0.20729, engine cases
    // ms-fillrows-*).
    let fills = matches!(text(0), "fill-down" | "fill-right");
    let mut shown: Vec<u32> = (entered.first.0..=entered.last.0)
        .filter(|row| !fills || !rejected.contains(&(entered.sheet, *row)))
        .collect();
    if shown.is_empty() {
        shown.extend(entered.first.0..=entered.last.0);
    }
    let some_rejected = shown.len() < entered.rows();
    for row in entered.first.0..=entered.last.0 {
        for column in entered.first.1..=entered.last.1 {
            let down = (row - entered.first.0) % turned.0 as u32;
            let right = (column - entered.first.1) % turned.1 as u32;
            let origin = match shown[..] {
                _ if !some_rejected => (source.first.0 + down, source.first.1 + right),
                _ if !shown.contains(&row) => (row, column),
                _ if text(0) == "fill-right" => (row, source.first.1),
                [only] => (only - 1, column),
                [first, ..] => (first, column),
                [] => continue,
            };
            let (Some(formula), Some(now)) = (from.get(&origin), to.get(&(row, column))) else {
                continue;
            };
            if is_fixed(source.sheet, origin) || is_fixed(entered.sheet, (row, column)) {
                continue;
            }
            let by = (
                i64::from(row) - i64::from(origin.0),
                i64::from(column) - i64::from(origin.1),
            );
            let Some(wanted) = copied(formula, by.0, by.1) else {
                continue;
            };
            judged += 1;
            if !reads_as(&plain(now), &wanted, by.0, by.1) {
                let wanted = written(&wanted);
                let place = cell_name((row, column));
                return (
                    judged,
                    Some((
                        "a formula was copied as another".to_owned(),
                        format!(
                            "{formula} of {} is {now} in {place}, not {wanted}",
                            cell_name(origin)
                        ),
                    )),
                );
            }
        }
    }
    (judged, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::parse_range;
    use std::path::{Path, PathBuf};

    #[test]
    fn what_a_formula_reads() {
        let read = |text| areas_read(text).map(|areas| format!("{areas:?}"));
        assert_eq!(
            read("=SUM('T-2'!$B4:B2,A:A)*1.5+TRUE").as_deref(),
            Some("[(Some(\"T-2\"), (2, 2), (4, 2)), (None, (1, 1), (1048576, 1))]")
        );
        for unsure in ["=Rate+A1", "=SUM(A1#)", "=OFFSET(A1,1,0)", "=Stock[Qty]"] {
            assert_eq!(read(unsure), None, "{unsure}");
        }
    }

    #[test]
    fn a_copy_of_whole_lines_may_be_an_error_where_its_ends_moved() {
        let reads = |now: &str, formula: &str, down, right| reads_as(now, &copied(formula, down, right).unwrap(), down, right);
        assert!(reads("=ROWS(A:A)", "=ROWS(A:A)", 1, 0) && reads("=ROWS(#REF!)", "=ROWS(A:A)", 1, 0));
        assert!(reads("=COLUMNS(DATA!#REF!)", "=COLUMNS(Data!1:1)", 0, 1));
        assert!(!reads("=ROWS(#REF!)", "=ROWS(A:A)", 0, 1) && !reads("=ROWS(B:B)", "=ROWS(A:A)", 1, 0));
        assert!(!reads("=ROWS(#REF!)", "=ROWS(A1:A9)", 1, 0));
    }

    #[test]
    fn a_fill_under_a_filter_copies_what_shows() {
        let texts = |cells: [&str; 4]| -> Texts {
            let cells = (2..).zip(cells).map(|(row, text)| ((row, 3), text.to_owned()));
            vec![("Grid".to_owned(), cells.collect())]
        };
        let before = texts(["=B2+1", "=B3+2", "=B4+4", "=B5+8"]);
        let step = ["fill-down", "Grid!C3:C5"].map(Value::from);
        let holds = |after, rejected: &[u32]| {
            let rejected: Vec<_> = rejected.iter().map(|row| (0, *row)).collect();
            miswritten(&step, &before, &texts(after), &[], &[], &rejected).1.is_none()
        };
        let plain = ["=B2+1", "=B3+2", "=B4+2", "=B5+2"];
        assert!(holds(plain, &[]) && holds(plain, &[3, 4, 5]));
        assert!(!holds(plain, &[4]) && !holds(plain, &[4, 5]));
        assert!(holds(["=B2+1", "=B3+2", "=B4+4", "=B5+2"], &[4]));
        assert!(holds(["=B2+1", "=B3+2", "=B4+4", "=B5+4"], &[3]));
        assert!(holds(["=B2+1", "=B3+1", "=B4+4", "=B5+8"], &[4, 5]));
        assert!(holds(["=B2+1", "=B3+2", "=B4+4", "=B5+4"], &[3, 4]));
        assert!(!holds(["=B2+1", "=B3+2", "=B4+4", "=B5+2"], &[]));
    }

    /// Every step Excel was recorded to take keeps the rules of this file, so they are Excel's. More answers can be
    /// named in WORKBOOK_FUZZ_EXCEL, folders apart by colons.
    #[test]
    fn excel_keeps_these_rules() {
        let own = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../crates/calc-host/tests/fixtures/engine"
        );
        let more = std::env::var("WORKBOOK_FUZZ_EXCEL").unwrap_or_default();
        let mut trouble = Vec::new();
        let (mut judged, mut files) = (0, 0);
        for root in std::iter::once(own).chain(more.split(':').filter(|root| !root.is_empty())) {
            let mut folders: Vec<PathBuf> = vec![Path::new(root).to_owned()];
            while let Some(folder) = folders.pop() {
                for entry in std::fs::read_dir(&folder).expect("a folder of answers") {
                    let path = entry.expect("an entry").path();
                    if path.is_dir() {
                        folders.push(path);
                    } else if path.ends_with("excel.json") {
                        files += 1;
                        judged += follow(&path, &mut trouble);
                    }
                }
            }
        }
        println!("{judged} formula texts of {files} workbooks");
        assert!(judged > 10_000, "only {judged} texts were judged");
        assert!(
            trouble.is_empty(),
            "{} steps\n{}",
            trouble.len(),
            trouble.join("\n")
        );
    }

    fn follow(path: &Path, trouble: &mut Vec<String>) -> usize {
        let text = std::fs::read_to_string(path).expect("an answer");
        let answer: Value =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).expect("JSON");
        let mut judged = 0;
        let mut before = Texts::new();
        let mut shows: BTreeMap<(String, At), String> = BTreeMap::new();
        let mut filter = None;
        let mut rejected = Vec::new();
        for state in answer["states"].as_array().expect("states") {
            let mut after = Texts::new();
            for sheet in state["sheets"].as_array().expect("sheets") {
                let name = sheet["name"].as_str().expect("a name").to_owned();
                // A sheet gives what changed since the state before, by its name.
                let held = before.iter().find(|(held, _)| *held == name);
                let mut cells = held.map(|(_, cells)| cells.clone()).unwrap_or_default();
                let place = |text: &str| parse_range(text).map(|range| range.0);
                for gone in sheet["formulas_gone"].as_array().into_iter().flatten() {
                    cells.remove(&gone.as_str().and_then(place).expect("a cell"));
                }
                for (at, formula) in sheet["formulas"].as_object().into_iter().flatten() {
                    let formula = formula.as_str().unwrap_or_default().to_owned();
                    cells.insert(place(at).expect("a cell"), formula);
                }
                after.push((name, cells));
            }
            let step = state["op"].as_array().cloned().unwrap_or_default();
            // Cells beside each other with one text are an array formula's, which the answer does not say. A name is
            // not renamed to one that is there, which Excel does without a word.
            let mut fixed = Vec::new();
            for (sheet, (_, cells)) in before.iter().enumerate() {
                for (at, text) in cells {
                    for next in [(at.0 + 1, at.1), (at.0, at.1 + 1)] {
                        if cells.get(&next) == Some(text) {
                            fixed.push(Area {
                                sheet,
                                first: *at,
                                last: next,
                            });
                        }
                    }
                }
            }
            // A formula entered before its sheet was there asks for a file and never follows the sheet.
            let unbound = path.ends_with("missing-sheet/excel.json")
                && step.first() == Some(&Value::from("delete-sheet"));
            // A table that would lose all its data rows keeps one, so other rows go than the step names.
            let kept_row = path.to_string_lossy().contains("list-rows-all-deleted")
                && step.first() == Some(&Value::from("delete-rows"));
            if state["error"].is_null()
                && !unbound
                && !kept_row
                && step.first() != Some(&Value::from("rename-name"))
            {
                let (count, wrong) = miswritten(&step, &before, &after, &fixed, &[], &rejected);
                judged += count;
                if let Some((kind, detail)) = wrong {
                    let case = path.parent().and_then(Path::file_name).expect("a folder");
                    trouble.push(format!("{case:?} {}: {kind}: {detail}", Value::Array(step.clone())));
                }
            }
            for sheet in state["sheets"].as_array().expect("sheets") {
                let name = sheet["name"].as_str().expect("a name");
                let key = |at: &str| (name.to_owned(), parse_range(at).expect("a cell").0);
                for gone in sheet["cells_gone"].as_array().into_iter().flatten() {
                    shows.remove(&key(gone.as_str().expect("a cell")));
                }
                for (at, value) in sheet["cells"].as_object().into_iter().flatten() {
                    shows.insert(key(at), value.as_str().unwrap_or_default().to_owned());
                }
            }
            if state["error"].is_null() {
                let op = step.first().and_then(Value::as_str).unwrap_or_default();
                match op {
                    "filter" => filter = Some(step.clone()),
                    "filter-off" => filter = None,
                    _ => {}
                }
                if op.starts_with("filter") {
                    rejected = (filter.as_deref())
                        .map(|step| rejects(step, &after, &shows))
                        .unwrap_or_default();
                }
            }
            before = after;
        }
        judged
    }

    /// The rows of the range it names that a filter for one word hides. The answers do not list hidden rows; for any
    /// other criterion none are given, and a fill is held to the rule without a filter.
    fn rejects(
        step: &[Value],
        texts: &Texts,
        shows: &BTreeMap<(String, At), String>,
    ) -> Vec<(usize, u32)> {
        let [_, range, field, key] = step else {
            return Vec::new();
        };
        let (Some(range), Some(field), Some(key)) = (range.as_str(), field.as_u64(), key.as_str())
        else {
            return Vec::new();
        };
        let Ok(range) = parse_range_ref(range) else {
            return Vec::new();
        };
        if key.is_empty() || !key.chars().all(char::is_alphabetic) {
            return Vec::new();
        }
        let sheet = (texts.iter())
            .position(|(name, _)| name.eq_ignore_ascii_case(&range.sheet))
            .expect("the filtered sheet");
        let column = range.first.1 + field as u32 - 1;
        let wanted = format!("s:{key}");
        (range.first.0 + 1..=range.last.0)
            .filter(|row| {
                let shown = shows.get(&(texts[sheet].0.clone(), (*row, column)));
                !shown.is_some_and(|shown| shown.eq_ignore_ascii_case(&wanted))
            })
            .map(|row| (sheet, row))
            .collect()
    }
}

//! What a workbook's own facts suggest next, and the plain instructions that can be read without an agent.
//! Both give an [`Offer`]: changes that a person sees through the workbook's preview and accepts or not.

use calc_skin::address::{address, column_letters, parse_address, quoted_sheet};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    Dependencies, DependencyTarget, ErrorOrigin, FillDirection, Issues, ModelChange, NameChange, NameScope, Provenance,
    RawValue, SourceRef, Structure, WorkbookCell,
};
use std::collections::{BTreeMap, BTreeSet};

/// At most this many suggestions stand beside the work.
const SHOWN: usize = 6;

/// Changes that nobody has accepted yet. One that changes nothing points to a cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub title: String,
    pub why: String,
    pub at: Key,
    pub changes: Vec<ModelChange>,
}

/// What the suggestions are made from: the cells around the work, and the workbook's own queries over the sheet.
#[derive(Clone, Copy)]
pub struct Facts<'a> {
    pub active: Key,
    pub sheet_name: &'a str,
    pub cells: &'a [WorkbookCell],
    pub structure: Option<&'a Structure>,
    pub issues: Option<&'a Issues>,
    pub dependencies: Option<&'a Dependencies>,
}

type Cells<'a> = BTreeMap<(u32, u32), &'a WorkbookCell>;

fn is_number(cell: &WorkbookCell) -> bool {
    matches!(cell.shown.provenance, Provenance::Literal | Provenance::Calculated { .. })
        && matches!(cell.shown.value, RawValue::Number { .. })
}

/// A number a person would add up: not a date, a time or a code with letters.
fn is_amount(cell: &WorkbookCell) -> bool {
    is_number(cell)
        && !cell.text.contains(['/', ':'])
        && cell.text.matches('-').count() < 2
        && !cell.text.chars().any(char::is_alphabetic)
}

fn label(cell: &WorkbookCell) -> Option<String> {
    match &cell.shown.value {
        RawValue::Text(text) if !is_formula(cell) => {
            Some(String::from_utf16_lossy(text).trim().trim_end_matches(':').to_owned()).filter(|text| !text.is_empty())
        }
        _ => None,
    }
}

fn is_formula(cell: &WorkbookCell) -> bool {
    cell.input.starts_with('=')
}

fn is_blank(cells: &Cells, row: u32, column: u32) -> bool {
    cells.get(&(row, column)).is_none_or(|cell| cell.input.is_empty() && cell.shown.value == RawValue::Blank)
}

fn is_total(cell: &WorkbookCell) -> bool {
    ["=SUM(", "=SUBTOTAL(", "=AVERAGE(", "=AGGREGATE("].iter().any(|start| cell.input.to_ascii_uppercase().starts_with(start))
}

/// Whether the formula reads a cell of its own row that moves along when it is filled down.
fn reads_its_row(formula: &str, row: u32) -> bool {
    formula
        .split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '$')
        .any(|word| parse_address(word).is_some_and(|(at, _)| at == row) && word.rfind('$').is_none_or(|sign| sign == 0))
}

/// The suggestions for this moment, the most useful first.
pub fn suggestions(facts: Facts) -> Vec<Offer> {
    let sheet = Sheet(facts.active.0, facts.active.1);
    let cells: Cells = facts.cells.iter().filter(|cell| (cell.at.0, cell.at.1) == (sheet.0, sheet.1))
        .map(|cell| ((cell.at.2, cell.at.3), cell)).collect();
    let mut offers = Vec::new();
    errors(facts, &mut offers);
    broken_patterns(facts, sheet, &mut offers);
    let mut next = Vec::new();
    unfinished_columns(sheet, &cells, &mut next);
    totals(sheet, &cells, &mut next);
    next.sort_by_key(|offer: &Offer| offer.at.3.abs_diff(facts.active.3) + offer.at.2.abs_diff(facts.active.2));
    offers.extend(next);
    names(facts, sheet, &cells, &mut offers);
    offers.truncate(SHOWN);
    offers
}

fn errors(facts: Facts, offers: &mut Vec<Offer>) {
    let Some(issues) = facts.issues else { return };
    let affected = |at| issues.roots.iter().find(|root| root.at == at).map_or(0, |root| root.affected);
    let mut sources: Vec<_> = issues.errors.iter()
        .filter(|error| matches!(error.origin, ErrorOrigin::Literal | ErrorOrigin::RootCandidate))
        .map(|error| (affected(error.at), error)).collect();
    sources.sort_by_key(|(affected, error)| (std::cmp::Reverse(*affected), error.at));
    offers.extend(sources.into_iter().take(2).map(|(affected, error)| Offer {
        title: format!("Look at {} in {}", error.code, address(error.at.2, error.at.3)),
        why: match affected {
            0 => "Nothing else shows this error because of it.".into(),
            1 => "One other cell shows an error because of it.".into(),
            more => format!("{more} other cells show an error because of it."),
        },
        at: error.at,
        changes: Vec::new(),
    }));
}

fn broken_patterns(facts: Facts, sheet: Sheet, offers: &mut Vec<Offer>) {
    let runs = facts.structure.into_iter().flat_map(|structure| &structure.runs);
    for run in runs.filter(|run| (run.extent.0.0, run.extent.0.1) == (sheet.0, sheet.1)) {
        for &at in run.exceptions.iter().take(2) {
            let Area(first, last) = run.extent;
            offers.push(Offer {
                title: format!("Give {} the formula of its column", address(at.2, at.3)),
                why: format!(
                    "{}:{} holds one formula, except here.", address(first.2, first.3), address(last.2, last.3)
                ),
                at,
                changes: vec![ModelChange::FillRange {
                    selected: Area(Key(at.0, at.1, at.2 - 1, at.3), at), direction: FillDirection::Down,
                }],
            });
        }
    }
}

/// Formulas that stop while the numbers beside them go on.
fn unfinished_columns(sheet: Sheet, cells: &Cells, offers: &mut Vec<Offer>) {
    for (&(row, column), cell) in cells {
        if column == 1 || !is_formula(cell) || cell.spill.is_some() || is_total(cell) || !reads_its_row(&cell.input, row) {
            continue;
        }
        let beside = |row| cells.get(&(row, column - 1)).copied().filter(|cell| is_number(cell) && !is_total(cell));
        if beside(row).is_none() {
            continue;
        }
        let more = (row + 1..).take_while(|&row| beside(row).is_some() && is_blank(cells, row, column)).count() as u32;
        if more == 0 {
            continue;
        }
        let (from, last) = (Key(sheet.0, sheet.1, row, column), row + more);
        offers.push(Offer {
            title: format!("Fill {} down to {}", address(row, column), address(last, column)),
            why: format!(
                "Column {} goes on for {more} more {}.", column_letters(column - 1), if more == 1 { "row" } else { "rows" }
            ),
            at: from,
            changes: vec![ModelChange::FillRange {
                selected: Area(from, Key(sheet.0, sheet.1, last, column)), direction: FillDirection::Down,
            }],
        });
    }
}

/// Headed columns of numbers that nothing adds up.
fn totals(sheet: Sheet, cells: &Cells, offers: &mut Vec<Offer>) {
    let columns: BTreeSet<u32> = cells.keys().map(|&(_, column)| column).collect();
    for column in columns {
        let rows: Vec<u32> = cells.iter().filter(|((_, at), cell)| *at == column && is_amount(cell)).map(|((row, _), _)| *row).collect();
        for run in rows.chunk_by(|above, below| above + 1 == *below) {
            let (Some(&first), Some(&last)) = (run.first(), run.last()) else { continue };
            let Some(head) = first.checked_sub(1).and_then(|row| cells.get(&(row, column))).and_then(|cell| label(cell)) else { continue };
            let lower = head.to_lowercase();
            let below = last + 1;
            let beside = [column.checked_sub(1), Some(column + 1)].into_iter().flatten()
                .any(|column| cells.get(&(below, column)).is_some_and(|cell| is_number(cell) && !is_total(cell)));
            let whole = format!("{}:{}", address(first, column), address(last, column));
            if run.len() < 2
                || beside
                || cells.get(&(last, column)).is_some_and(|cell| is_total(cell))
                || !is_blank(cells, below, column)
                || !is_blank(cells, below + 1, column)
                || ["year", "date", "rate", "price", "id", "%"].iter().any(|word| lower.split_whitespace().any(|own| own == *word))
                || cells.values().any(|cell| is_formula(cell) && cell.input.replace('$', "").contains(&whole))
            {
                continue;
            }
            let at = Key(sheet.0, sheet.1, below, column);
            offers.push(Offer {
                title: format!("Add up {head} in {}", address(below, column)),
                why: format!("{} numbers stand in {whole} without a total.", run.len()),
                at,
                changes: vec![ModelChange::Enter { at, text: format!("=SUM({whole})"), over: false }],
            });
        }
    }
}

/// Labelled inputs that formulas read by address alone.
fn names(facts: Facts, sheet: Sheet, cells: &Cells, offers: &mut Vec<Offer>) {
    let (Some(graph), Some(structure)) = (facts.dependencies, facts.structure) else { return };
    let read: BTreeSet<Key> = graph.edges.iter().flat_map(|edge| [edge.from, edge.to])
        .filter_map(|node| match graph.nodes.get(node)? {
            DependencyTarget::Source(SourceRef::Cells { areas, .. }) => match areas.as_slice() {
                [Area(first, last)] if first == last => Some(*first),
                _ => None,
            },
            _ => None,
        })
        .filter(|at| (at.0, at.1) == (sheet.0, sheet.1))
        .collect();
    for at in read {
        let Some(cell) = cells.get(&(at.2, at.3)).filter(|cell| is_number(cell) && !is_formula(cell)) else { continue };
        let Some(name) = at.3.checked_sub(1).and_then(|column| cells.get(&(at.2, column)))
            .and_then(|cell| label(cell)).and_then(|label| name_of(&label)) else { continue };
        // A name beside a column of numbers is a row's label, not an input's.
        let column = cells.get(&(at.2 + 1, at.3)).is_some_and(|below| is_number(below))
            && cells.get(&(at.2, at.3 + 1)).is_some_and(|beside| is_number(beside));
        if column || structure.ports.iter().any(|port| port.area == Area(at, at) || port.name.eq_ignore_ascii_case(&name)) {
            continue;
        }
        offers.push(Offer {
            title: format!("Name {} {name}", address(at.2, at.3)),
            why: format!("Formulas read {} here. With a name they can say so.", cell.text),
            at,
            changes: vec![define(&name, facts.sheet_name, Area(at, at))],
        });
    }
}

fn define(name: &str, sheet: &str, area: Area) -> ModelChange {
    let fixed = |at: Key| format!("${}${}", column_letters(at.3), at.2);
    let cells = if area.0 == area.1 { fixed(area.0) } else { format!("{}:{}", fixed(area.0), fixed(area.1)) };
    ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: name.into(), formula: format!("={}!{cells}", quoted_sheet(sheet)), comment: None },
    }
}

/// The defined name a label asks for: `Interest rate` is `Interest_rate`.
fn name_of(label: &str) -> Option<String> {
    let words: Vec<&str> = label.split(|letter: char| !letter.is_alphanumeric() && letter != '_').filter(|word| !word.is_empty()).collect();
    let name = words.join("_");
    let taken = parse_address(&name.to_ascii_uppercase()).is_some() || matches!(name.to_ascii_uppercase().as_str(), "R" | "C");
    (name.starts_with(|first: char| first.is_alphabetic()) && !taken && name.len() <= 64).then_some(name)
}

/// Where an instruction is given.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub selected: Area,
    pub sheets: &'a [(Sheet, String)],
}

/// What an instruction asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    Offer(Offer),
    GoTo(Key),
    Undo,
    Accept,
    Reject,
    /// Nothing here can read it.
    Unread,
}

/// Instructions that are read, as a person may write them.
pub const EXAMPLES: [&str; 6] = [
    "put Item, Price, Total across A1",
    "put 3, 4, 5 down B2",
    "set C2 to B2*1.15",
    "fill C2 down to C4",
    "sum C2:C4",
    "name B1 Rate",
];

/// Reads one instruction. There is no guessing: what is not one of the known forms is [`Reading::Unread`].
pub fn read(text: &str, place: Place) -> Reading {
    let text = text.trim();
    let plain = text.trim_end_matches(['.', '!', '?']).trim_end();
    if text.starts_with('=') && text.len() > 1 {
        return Reading::Offer(enter(text, Area(place.selected.0, place.selected.0), place));
    }
    match plain.to_ascii_lowercase().as_str() {
        "undo" | "undo that" => return Reading::Undo,
        "accept" | "accept it" | "yes" | "ok" | "okay" => return Reading::Accept,
        "reject" | "reject it" | "dismiss" | "no" => return Reading::Reject,
        "add a sheet" | "add sheet" | "new sheet" => {
            let after = Sheet(place.selected.0.0, place.selected.0.1);
            return Reading::Offer(Offer {
                title: "Add a sheet".into(), why: "It goes after this one.".into(), at: place.selected.0,
                changes: vec![ModelChange::InsertWorksheetAfter { after }],
            });
        }
        _ => {}
    }
    instruction(plain, text, place).unwrap_or(Reading::Unread)
}

fn after<'t>(text: &'t str, starts: &[&str]) -> Option<&'t str> {
    starts.iter().find_map(|start| {
        let head = text.get(..start.len())?;
        head.eq_ignore_ascii_case(start).then(|| text[start.len()..].trim())
    })
}

/// Splits at the last `word` between spaces.
fn apart<'t>(text: &'t str, word: &str) -> Option<(&'t str, &'t str)> {
    let at = text.to_ascii_lowercase().rfind(&format!(" {word} "))?;
    Some((text[..at].trim(), text[at + word.len() + 2..].trim())).filter(|(left, right)| !left.is_empty() && !right.is_empty())
}

fn instruction(plain: &str, text: &str, place: Place) -> Option<Reading> {
    if let Some(target) = after(plain, &["go to ", "show "]) {
        return cells(target, place).map(|area| Reading::GoTo(area.0));
    }
    if let Some(target) = after(plain, &["clear "]) {
        let area = cells(target, place)?;
        return Some(Reading::Offer(Offer {
            title: format!("Clear {}", spelled(area)), why: "The formats stay.".into(), at: area.0,
            changes: vec![ModelChange::ClearContents { areas: vec![area] }],
        }));
    }
    if let Some(rest) = after(plain, &["rename this sheet to ", "rename this sheet ", "call this sheet "]) {
        let sheet = Sheet(place.selected.0.0, place.selected.0.1);
        return Some(Reading::Offer(Offer {
            title: format!("Rename this sheet {rest}"), why: "Formulas that read it follow.".into(), at: place.selected.0,
            changes: vec![ModelChange::RenameSheet { sheet, name: rest.into() }],
        }));
    }
    if let Some(rest) = after(plain, &["name ", "call "]) {
        let (target, name) = rest.split_once(' ')?;
        let (area, name) = (cells(target, place)?, name_of(after(name, &["as "]).unwrap_or(name))?);
        return Some(Reading::Offer(Offer {
            title: format!("Name {} {name}", spelled(area)), why: "Formulas can use the name.".into(), at: area.0,
            changes: vec![define(&name, place.sheet_name(area.0)?, area)],
        }));
    }
    if let Some(rest) = after(plain, &["fill ", "copy "]) {
        let (from, to) = apart(rest, "down to").or_else(|| apart(rest, "right to")).or_else(|| apart(rest, "to"))?;
        return fill(cells(from, place)?, cells(to, place)?).map(Reading::Offer);
    }
    for (said, function) in [
        ("sum ", "SUM"), ("total ", "SUM"), ("add up ", "SUM"), ("average ", "AVERAGE"), ("maximum ", "MAX"), ("max ", "MAX"),
        ("minimum ", "MIN"), ("min ", "MIN"), ("count ", "COUNT"),
    ] {
        if let Some(rest) = after(plain, &[said]) {
            return aggregate(function, after(rest, &["of "]).unwrap_or(rest), place).map(Reading::Offer);
        }
    }
    if let Some(rest) = after(text, &["put ", "enter ", "write "]) {
        let trimmed = rest.trim_end_matches('.');
        for (word, across) in [("across", true), ("down", false)] {
            if let Some((values, start)) = apart(trimmed, word)
                && let Some(area) = cells(start, place).filter(|area| area.0 == area.1)
            {
                return spread(values, area.0, across).map(Reading::Offer);
            }
        }
        let (value, target) = apart(trimmed, "in").or_else(|| apart(trimmed, "into"))?;
        return Some(Reading::Offer(enter(&meant(value), cells(target, place)?, place)));
    }
    let (target, value) = match after(text, &["set "]) {
        Some(rest) => rest.split_once(" to ").or_else(|| rest.split_once('='))?,
        None => text.split_once('=').or_else(|| text.split_once(" is "))?,
    };
    let (area, value) = (cells(target.trim(), place)?, value.trim());
    (!value.is_empty()).then(|| Reading::Offer(enter(&meant(value), area, place)))
}

impl Place<'_> {
    fn sheet_name(&self, at: Key) -> Option<&str> {
        self.sheets.iter().find(|(sheet, _)| (sheet.0, sheet.1) == (at.0, at.1)).map(|(_, name)| name.as_str())
    }
}

/// `B4`, `B2:B4`, `B2 to B4`, `Costs!B4`, or `here` for the selection.
fn cells(text: &str, place: Place) -> Option<Area> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("here") || text.eq_ignore_ascii_case("this") {
        return Some(place.selected);
    }
    let (sheet, text) = match text.rsplit_once('!') {
        Some((name, rest)) => {
            let name = name.trim_matches('\'').replace("''", "'");
            (place.sheets.iter().find(|(_, own)| own.eq_ignore_ascii_case(&name))?.0, rest)
        }
        None => (Sheet(place.selected.0.0, place.selected.0.1), text),
    };
    let (first, last) = text.split_once(':').or_else(|| apart(text, "to")).or_else(|| apart(text, "through")).unwrap_or((text, text));
    let at = |text: &str| parse_address(&text.trim().to_ascii_uppercase());
    let ((top, left), (bottom, right)) = (at(first)?, at(last)?);
    Some(Area(
        Key(sheet.0, sheet.1, top.min(bottom), left.min(right)), Key(sheet.0, sheet.1, top.max(bottom), left.max(right)),
    ))
}

fn spelled(area: Area) -> String {
    let first = address(area.0.2, area.0.3);
    if area.0 == area.1 { first } else { format!("{first}:{}", address(area.1.2, area.1.3)) }
}

/// A sum of cells said without its equals sign is a formula. Anything else is entered as it was written.
fn meant(value: &str) -> String {
    let mut cell = false;
    let mut words = value.split(['+', '-', '*', '/', '^', '(', ')', ',', ':']).map(str::trim).filter(|word| !word.is_empty());
    let sum = !value.starts_with('=')
        && value.contains(['+', '-', '*', '/', '^', '('])
        && words.all(|word| {
            let here = parse_address(&word.to_ascii_uppercase()).is_some();
            cell |= here;
            here || word.trim_end_matches('%').parse::<f64>().is_ok()
                || (word.chars().all(|letter| letter.is_ascii_alphabetic()) && value.contains(&format!("{word}(")))
        });
    if sum && cell { format!("={}", value.trim()) } else { value.trim().to_owned() }
}

fn enter(text: &str, area: Area, place: Place) -> Offer {
    let items: Vec<&str> = text.split(',').map(str::trim).collect();
    let (rows, columns) = (area.1.2 - area.0.2 + 1, area.1.3 - area.0.3 + 1);
    let each = !text.starts_with('=') && items.len() > 1 && (rows == 1 || columns == 1) && u64::from(rows) * u64::from(columns) == items.len() as u64;
    if each && let Some(offer) = spread(text, area.0, rows == 1) {
        return offer;
    }
    let whole = spelled(area);
    let target = match place.sheet_name(area.0) {
        Some(name) if (area.0.0, area.0.1) != (place.selected.0.0, place.selected.0.1) => format!("{}!{whole}", quoted_sheet(name)),
        _ => whole,
    };
    Offer {
        title: format!("Enter {text} in {target}"),
        why: String::new(),
        at: area.0,
        changes: vec![if area.0 == area.1 {
            ModelChange::Enter { at: area.0, text: text.into(), over: false }
        } else {
            ModelChange::EnterSelection { at: area.0, areas: vec![area], text: text.into(), over: false }
        }],
    }
}

/// One value in each cell from `at`, across or down.
fn spread(values: &str, at: Key, across: bool) -> Option<Offer> {
    let items: Vec<&str> = values.split(',').map(str::trim).collect();
    let place = |index: usize| {
        let step = index as u32;
        if across { Key(at.0, at.1, at.2, at.3 + step) } else { Key(at.0, at.1, at.2 + step, at.3) }
    };
    let last = place(items.len() - 1);
    last.cell()?;
    Some(Offer {
        title: format!("Enter {} in {}", items.join(", "), spelled(Area(at, last))),
        why: String::new(),
        at,
        changes: items.iter().enumerate().filter(|(_, item)| !item.is_empty())
            .map(|(index, item)| ModelChange::Enter { at: place(index), text: meant(item), over: false }).collect(),
    })
}

fn fill(from: Area, to: Area) -> Option<Offer> {
    let whole = Area(from.0, to.1);
    let down = from.0.2 == from.1.2 && from.1.3 == to.1.3 && to.1.2 > from.1.2;
    let right = from.0.3 == from.1.3 && from.1.2 == to.1.2 && to.1.3 > from.1.3;
    let direction = match (down, right) {
        (true, false) => FillDirection::Down,
        (false, true) => FillDirection::Right,
        _ => return None,
    };
    ((from.0.0, from.0.1) == (to.0.0, to.0.1)).then(|| Offer {
        title: format!("Fill {} to {}", spelled(from), address(to.1.2, to.1.3)),
        why: String::new(),
        at: from.0,
        changes: vec![ModelChange::FillRange { selected: whole, direction }],
    })
}

/// The result goes where it is told, else below a column or to the right of a row.
fn aggregate(function: &str, rest: &str, place: Place) -> Option<Offer> {
    let (source, target) = match apart(rest, "in").or_else(|| apart(rest, "into")) {
        Some((source, target)) => (cells(source, place)?, Some(cells(target, place)?.0)),
        None => (cells(rest, place)?, None),
    };
    let Area(first, last) = source;
    let at = match target {
        Some(at) => at,
        None if first.3 == last.3 => Key(last.0, last.1, last.2 + 1, last.3),
        None if first.2 == last.2 => Key(last.0, last.1, last.2, last.3 + 1),
        None => return None,
    };
    at.cell()?;
    let sheet = if (at.0, at.1) == (first.0, first.1) { String::new() } else { format!("{}!", quoted_sheet(place.sheet_name(first)?)) };
    let text = format!("={function}({sheet}{})", spelled(source));
    Some(Offer { title: format!("Enter {text} in {}", address(at.2, at.3)), why: String::new(), at, changes: vec![ModelChange::Enter { at, text, over: false }] })
}

/// Speech as it would be written: `b 2 times c 2` is `b2*c2`.
pub fn written(speech: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut heard = speech.split_whitespace().peekable();
    while let Some(word) = heard.next() {
        let lower = word.to_ascii_lowercase();
        let next = heard.peek().map(|word| word.to_ascii_lowercase());
        let sign = match (lower.as_str(), next.as_deref()) {
            ("equals", _) => Some("="),
            ("plus", _) => Some("+"),
            ("minus", _) => Some("-"),
            ("times", _) => Some("*"),
            ("multiplied" | "divided", Some("by")) => {
                heard.next();
                Some(if lower == "divided" { "/" } else { "*" })
            }
            _ => None,
        };
        if let Some(sign) = sign {
            words.push(sign.into());
            continue;
        }
        let column = lower.len() == 1 && lower.starts_with(|letter: char| letter.is_ascii_alphabetic());
        match next.filter(|next| column && next.trim_end_matches([',', '.']).parse::<u32>().is_ok()) {
            Some(number) => {
                heard.next();
                words.push(format!("{}{number}", lower.to_ascii_uppercase()));
            }
            None => words.push(word.to_owned()),
        }
    }
    let mut text = String::new();
    for word in words {
        let sign = |word: &str| ["=", "+", "-", "*", "/"].contains(&word);
        if !text.is_empty() && !sign(&word) && !text.ends_with(['=', '+', '-', '*', '/']) {
            text.push(' ');
        }
        text.push_str(&word);
    }
    text
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use calc_skin::{FormulaRun, Shown};

    fn at(text: &str) -> Key {
        let (row, column) = parse_address(text).unwrap();
        Key(0, 0, row, column)
    }

    fn cell(name: &str, input: &str, shown: f64) -> WorkbookCell {
        let value = match (input.starts_with('='), input.parse::<f64>()) {
            (true, _) => RawValue::Number { bits: shown.to_bits() },
            (_, Ok(number)) => RawValue::Number { bits: number.to_bits() },
            _ => RawValue::Text(input.encode_utf16().collect()),
        };
        let shown = Shown { value: value.clone(), provenance: Provenance::Literal };
        serde_json::from_value(serde_json::json!({
            "at": at(name), "input": input, "text": value.display(), "shown": shown, "spill": null, "style": 0,
        })).unwrap()
    }

    fn facts<'a>(cells: &'a [WorkbookCell], structure: Option<&'a Structure>) -> Facts<'a> {
        Facts { active: at("A1"), sheet_name: "Sheet1", cells, structure, issues: None, dependencies: None }
    }

    fn titles(offers: &[Offer]) -> Vec<&str> {
        offers.iter().map(|offer| offer.title.as_str()).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_uzzx8__suggestions_follow_the_work() {
        let mut cells = vec![
            cell("A1", "Item", 0.), cell("B1", "Cost", 0.), cell("C1", "With tax", 0.),
            cell("A2", "Desk", 0.), cell("B2", "100", 0.), cell("C2", "=B2*1.15", 115.),
            cell("A3", "Lamp", 0.), cell("B3", "20", 0.), cell("A4", "Chair", 0.), cell("B4", "60", 0.),
        ];
        assert_eq!(titles(&suggestions(facts(&cells, None))), ["Fill C2 down to C4", "Add up Cost in B5"]);
        cells.extend([cell("C3", "=B3*1.15", 23.), cell("C4", "=B4*1.15", 69.)]);
        assert_eq!(titles(&suggestions(facts(&cells, None))), ["Add up Cost in B5", "Add up With tax in C5"]);
        cells.push(cell("B5", "=SUM(B2:B4)", 180.));
        assert_eq!(titles(&suggestions(facts(&cells, None))), ["Add up With tax in C5"]);
        cells.push(cell("C5", "=SUM(C2:C4)", 207.));
        assert!(suggestions(facts(&cells, None)).is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_uzzx8__a_cell_that_breaks_its_column_can_take_the_formula() {
        let structure = Structure {
            runs: vec![FormulaRun {
                extent: Area(at("C2"), at("C6")), r1c1: "=RC[-1]*2".into(),
                members: vec![Area(at("C2"), at("C3")), Area(at("C5"), at("C6"))], exceptions: vec![at("C4")],
            }],
            tables: Vec::new(), formulas: 4, standalone: Vec::new(), ports: Vec::new(), port_count: 0, values: Vec::new(), value_count: 0,
        };
        let offers = suggestions(facts(&[], Some(&structure)));
        assert_eq!(titles(&offers), ["Give C4 the formula of its column"]);
        assert_eq!(offers[0].changes, [ModelChange::FillRange { selected: Area(at("C3"), at("C4")), direction: FillDirection::Down }]);
    }

    fn told(text: &str) -> Reading {
        let sheets = [(Sheet(0, 0), "Sheet1".to_owned()), (Sheet(1, 0), "My Costs".to_owned())];
        read(text, Place { selected: Area(at("D4"), at("D4")), sheets: &sheets })
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_uzzx8__plain_instructions_become_changes() {
        let enter = |name: &str, text: &str| ModelChange::Enter { at: at(name), text: text.into(), over: false };
        for (text, changes) in [
            ("set B4 to 5", vec![enter("B4", "5")]),
            ("b4 = 7%", vec![enter("B4", "7%")]),
            ("=A1+1", vec![enter("D4", "=A1+1")]),
            ("Put =SUM(A1:A3) in here.", vec![enter("D4", "=SUM(A1:A3)")]),
            ("set C2 to B2*1.15", vec![enter("C2", "=B2*1.15")]),
            ("set C2 to round(B2, 2)", vec![enter("C2", "=round(B2, 2)")]),
            ("put Item, Price across A1", vec![enter("A1", "Item"), enter("B1", "Price")]),
            ("put 3, 4 down B2", vec![enter("B2", "3"), enter("B3", "4")]),
            ("put Cape Town, ZA in A1", vec![enter("A1", "Cape Town, ZA")]),
            ("put a, b in A1:A2", vec![enter("A1", "a"), enter("A2", "b")]),
            ("sum B2 to B4", vec![enter("B5", "=SUM(B2:B4)")]),
            ("average of B2:D2 in F1", vec![enter("F1", "=AVERAGE(B2:D2)")]),
            ("fill C2 down to C4", vec![ModelChange::FillRange { selected: Area(at("C2"), at("C4")), direction: FillDirection::Down }]),
            ("clear A1:B2", vec![ModelChange::ClearContents { areas: vec![Area(at("A1"), at("B2"))] }]),
            ("name B1 Interest rate", vec![define("Interest_rate", "Sheet1", Area(at("B1"), at("B1")))]),
            ("set 'My Costs'!A1 to 1", vec![ModelChange::Enter { at: Key(1, 0, 1, 1), text: "1".into(), over: false }]),
        ] {
            let Reading::Offer(offer) = told(text) else { panic!("{text} was not read") };
            assert_eq!(offer.changes, changes, "{text}");
        }
        for text in ["", "=", "make it nicer", "why is this so high?", "sum", "fill C2 down to D9", "name B1 A1", "set Q9999999 to 1", "put 1 in"] {
            assert_eq!(told(text), Reading::Unread, "{text}");
        }
        for example in EXAMPLES {
            assert!(matches!(told(example), Reading::Offer(_)), "{example}");
        }
        assert_eq!((told("Undo."), told("yes"), told("no")), (Reading::Undo, Reading::Accept, Reading::Reject));
        assert_eq!(told("go to B7"), Reading::GoTo(at("B7")));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_uzzx8__speech_is_written_as_a_person_would() {
        for (heard, text) in [
            ("set c 2 to b 2 times 1.15", "set C2 to B2*1.15"),
            ("sum B2 to B4", "sum B2 to B4"),
            ("b 4 equals 7", "B4=7"),
            ("set d 1 to a 1 divided by b 1", "set D1 to A1/B1"),
            ("put a desk in a 2", "put a desk in A2"),
        ] {
            assert_eq!(written(heard), text);
        }
    }
}

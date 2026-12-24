//! What a board shows, read from the cells of one table. It groups rows and picks a column to group by. It works
//! out no number: a total comes from the engine, through [`total`].

use calc_skin::grid::{Area, Key};
use calc_skin::{TableInfo, WorkbookCell};
use std::collections::BTreeMap;

/// The most rows a board draws. The board says so when the table has more.
pub const ROWS: u32 = 200;
/// A column with more different values than this makes no useful board by itself.
const GROUPS: usize = 8;

/// A name that covers a list, seen as a table: its first row holds the headers. The list can come from a formula.
/// The columns are read with the cells.
pub fn named(port: &calc_skin::NamedPort) -> Option<TableInfo> {
    let Area(first, last) = port.area;
    (last.2 > first.2 && last.3 > first.3).then(|| TableInfo {
        name: port.name.clone(), area: port.area, headers: 1, totals: 0, columns: Vec::new(),
    })
}

/// The columns of a list, from the cells of its first row.
pub fn headers(area: Area, cells: &[WorkbookCell]) -> Vec<String> {
    let Area(first, last) = area;
    (first.3..=last.3)
        .map(|column| {
            cells.iter().find(|cell| (cell.at.2, cell.at.3) == (first.2, column))
                .map_or_else(|| calc_skin::address::column_letters(column), |cell| cell.text.clone())
        })
        .collect()
}

/// The rows between the headers and the totals.
pub fn body(table: &TableInfo) -> Option<Area> {
    let Area(first, last) = table.area;
    let (top, bottom) = (first.2 + table.headers, last.2.checked_sub(table.totals)?);
    (top <= bottom).then_some(Area(Key(first.0, first.1, top, first.3), Key(last.0, last.1, bottom, last.3)))
}

/// The part of the table a board reads.
pub fn drawn(body: Area) -> Area {
    let Area(first, last) = body;
    Area(first, Key(last.0, last.1, last.2.min(first.2 + ROWS - 1), last.3))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub text: String,
    /// What gives the same value when it is entered in another row.
    pub entry: String,
    pub formula: bool,
    pub fill: Option<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub row: u32,
    pub fields: Vec<Field>,
}

/// The drawn rows of a table that hold something, from the top.
pub fn cards(table: &TableInfo, cells: &[WorkbookCell]) -> Vec<Card> {
    let first = table.area.0.3;
    let empty = Field { text: String::new(), entry: String::new(), formula: false, fill: None };
    let mut rows = BTreeMap::<u32, Vec<Field>>::new();
    for cell in cells {
        let Some(column) = cell.at.3.checked_sub(first).map(|at| at as usize).filter(|at| *at < table.columns.len()) else {
            continue;
        };
        rows.entry(cell.at.2).or_insert_with(|| vec![empty.clone(); table.columns.len()])[column] = Field {
            text: cell.text.clone(),
            entry: cell.input.clone(),
            formula: cell.input.starts_with('=') || cell.spill.is_some(),
            fill: cell.conditional_fill.or(cell.solid_fill),
        };
    }
    rows.into_iter()
        .map(|(row, fields)| Card { row, fields })
        .filter(|card| card.fields.iter().any(|field| !field.text.is_empty()))
        .collect()
}

/// Excel compares text without regard to case, and so does a board.
fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub text: String,
    pub entry: String,
    /// The rows of its cards.
    pub rows: Vec<u32>,
    /// How many rows of the table it has. A long table has more of them than cards.
    pub count: usize,
}

/// A value of a column, as the engine counted it over the whole table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counted {
    pub text: String,
    pub entry: String,
    pub count: usize,
}

/// The groups of a column: first the values `known` before, so that a group whose last card leaves stays on the
/// board, then the others in the order of the table, then those that no card shows.
pub fn groups(cards: &[Card], column: usize, known: &[(String, String)], counted: &[Counted]) -> Vec<Group> {
    let new = |text: &str, entry: &str| Group { text: text.into(), entry: entry.into(), rows: Vec::new(), count: 0 };
    let mut groups: Vec<Group> = known.iter().map(|(text, entry)| new(text, entry)).collect();
    for card in cards {
        let Some(field) = card.fields.get(column) else { continue };
        let at = groups.iter().position(|group| same(&group.text, &field.text)).unwrap_or_else(|| {
            groups.push(new(&field.text, &field.entry));
            groups.len() - 1
        });
        groups[at].rows.push(card.row);
        groups[at].count += 1;
    }
    for value in counted {
        match groups.iter_mut().find(|group| same(&group.text, &value.text)) {
            Some(group) => group.count = value.count,
            None => groups.push(Group { count: value.count, ..new(&value.text, &value.entry) }),
        }
    }
    groups
}

/// The column that makes the best board: typed values, at least two of them, that repeat most. A column whose
/// values all differ, such as a name or a date, makes none.
pub fn suggested(cards: &[Card], columns: usize, list: bool) -> Option<usize> {
    (0..columns)
        .filter(|column| list || !cards.iter().any(|card| card.fields[*column].formula))
        // Numbers and dates are measures, seldom steps.
        .filter(|column| cards.iter().any(|card| card.fields[*column].text.chars().any(char::is_alphabetic)))
        .map(|column| (groups(cards, column, &[], &[]).len(), column))
        .filter(|(count, _)| (2..=GROUPS).contains(count) && *count < cards.len())
        // The later of two equal columns: a step is usually written after what it is about.
        .min_by_key(|(count, column)| (count.abs_diff(4), std::cmp::Reverse(*column)))
        .map(|(_, column)| column)
}

/// The columns whose drawn values are all numbers, which a group can add up.
pub fn numbers(table: &TableInfo, cells: &[WorkbookCell]) -> Vec<usize> {
    let of = |column: usize| {
        let at = table.area.0.3 + column as u32;
        let mut values = cells.iter().filter(|cell| cell.at.3 == at).map(|cell| &cell.shown.value).peekable();
        values.peek().is_some() && values.all(|value| matches!(value, calc_skin::RawValue::Number { .. }))
    };
    (0..table.columns.len()).filter(|column| of(*column)).collect()
}

fn reference(table: &TableInfo, column: usize) -> String {
    let name: String = table.columns[column]
        .chars()
        .flat_map(|letter| matches!(letter, '[' | ']' | '#' | '\'' | '@').then_some('\'').into_iter().chain([letter]))
        .collect();
    format!("{}[{name}]", table.name)
}

/// A column's cells without its header, as a formula reads them.
fn column_of(table: &TableInfo, list: bool, column: usize) -> String {
    if list { format!("INDEX(DROP({},1),0,{})", table.name, column + 1) } else { reference(table, column) }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// The formula the engine works out for a group's total, over the whole table and not only the drawn rows.
pub fn total(table: &TableInfo, list: bool, column: usize, group: &Group, of: usize, format: &str) -> Option<String> {
    let (groups, values) = (column_of(table, list, column), column_of(table, list, of));
    // The group's value is read from one of its own rows, so a date or a number is compared as itself. A group
    // without a card has no such row, and its value is written out.
    let value = match group.rows.first() {
        _ if group.text.is_empty() => quoted(""),
        Some(row) => format!("INDEX({groups},{})", row + 1 - body(table)?.0.2),
        None if group.count == 0 => return None,
        None if group.entry.parse::<f64>().is_ok() || matches!(group.entry.as_str(), "TRUE" | "FALSE") => group.entry.clone(),
        None => quoted(&group.entry),
    };
    Some(format!("=TEXT(SUM(IF({groups}={value},{values})),{})", quoted(format)))
}

/// The formula for the values of a column with the text each is shown as and its number of rows. A board of more
/// than `GROUPS` lanes is no board, so there are at most a few times as many.
pub fn counts(table: &TableInfo, list: bool, column: usize, format: &str) -> String {
    let all = column_of(table, list, column);
    format!(
        "=LET(all,{all},own,TAKE(UNIQUE(FILTER(all,all<>\"\")),{}),HSTACK(own,TEXT(own,{}),MAP(own,LAMBDA(one,SUM(--(all=one))))))",
        GROUPS * 4, quoted(format)
    )
}

/// Reads the answer to [`counts`], an array written as in a formula. An error in place of it gives nothing.
pub fn counted(literal: &str) -> Vec<Counted> {
    let Some(mut rest) = literal.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) else { return Vec::new() };
    let mut values = Vec::new();
    while !rest.is_empty() {
        if let Some(text) = rest.strip_prefix('"') {
            let mut end = 0;
            while let Some(at) = text[end..].find('"') {
                end += at;
                if !text[end + 1..].starts_with('"') {
                    break;
                }
                end += 2;
            }
            values.push(text[..end].replace("\"\"", "\""));
            rest = text.get(end + 1..).unwrap_or_default();
        } else {
            let end = rest.find([',', ';']).unwrap_or(rest.len());
            values.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
        rest = rest.strip_prefix([',', ';']).unwrap_or(rest);
    }
    values.chunks_exact(3)
        .filter_map(|row| Some(Counted { entry: row[0].clone(), text: row[1].clone(), count: row[2].parse().ok()? }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(row: u32, texts: &[&str]) -> Card {
        let field = |text: &&str| Field {
            text: text.trim_start_matches('=').into(), entry: (*text).into(), formula: text.starts_with('='), fill: None,
        };
        Card { row, fields: texts.iter().map(field).collect() }
    }

    fn jobs() -> Vec<Card> {
        vec![
            card(5, &["Harbour", "Quoted", "=Yes"]),
            card(6, &["Mill", "Won", "=No"]),
            card(7, &["Depot", "quoted", "=No"]),
        ]
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rows_group_by_value_and_an_emptied_group_stays() {
        let found = groups(&jobs(), 1, &[("Lost".into(), "Lost".into())], &[]);
        let seen: Vec<_> = found.iter().map(|group| (group.text.as_str(), group.rows.clone())).collect();
        assert_eq!(seen, [("Lost", vec![]), ("Quoted", vec![5, 7]), ("Won", vec![6])]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_suggested_column_is_typed_and_repeats() {
        assert_eq!(suggested(&jobs(), 3, false), Some(1), "names all differ and Yes/No is worked out");
        assert_eq!(suggested(&jobs()[..1], 3, false), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_total_is_a_formula_over_the_whole_table() {
        let table = TableInfo {
            name: "Jobs".into(), area: Area(Key(0, 1, 4, 1), Key(0, 1, 7, 3)), headers: 1, totals: 0,
            columns: vec!["Job".into(), "Status".into(), "Value [R]".into()],
        };
        let found = groups(&jobs(), 1, &[], &[]);
        assert_eq!(
            total(&table, false, 1, &found[1], 2, "#,##0 \"R\"").as_deref(),
            Some(r##"=TEXT(SUM(IF(Jobs[Status]=INDEX(Jobs[Status],2),Jobs[Value '[R']])),"#,##0 ""R""")"##)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_long_table_has_the_engines_counts_and_the_groups_no_card_shows() {
        let counted = counted(r#"{"Won","Won",7;"Say ""no"", or; so","Say ""no"", or; so",12;46023,"2026-01-01",3}"#);
        let seen: Vec<_> = counted.iter().map(|value| (value.entry.as_str(), value.text.as_str(), value.count)).collect();
        assert_eq!(seen, [("Won", "Won", 7), ("Say \"no\", or; so", "Say \"no\", or; so", 12), ("46023", "2026-01-01", 3)]);
        assert_eq!(super::counted("#VALUE!"), []);

        let found = groups(&jobs(), 1, &[], &counted);
        let seen: Vec<_> = found.iter().map(|group| (group.text.as_str(), group.rows.len(), group.count)).collect();
        assert_eq!(seen, [("Quoted", 2, 2), ("Won", 1, 7), ("Say \"no\", or; so", 0, 12), ("2026-01-01", 0, 3)]);
        let table = TableInfo {
            name: "Jobs".into(), area: Area(Key(0, 1, 4, 1), Key(0, 1, 7, 2)), headers: 1, totals: 0,
            columns: vec!["Due".into(), "Value".into()],
        };
        assert_eq!(total(&table, false, 0, &found[3], 1, "0").as_deref(), Some(r#"=TEXT(SUM(IF(Jobs[Due]=46023,Jobs[Value])),"0")"#));
    }
}

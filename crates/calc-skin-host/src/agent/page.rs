//! A page about the workbook in the agent's own window (dc-uzzx8), by the MCP Apps extension of the protocol
//! (<https://modelcontextprotocol.io/extensions/apps>). The agent names cells and says how to show them; it never gives
//! their values, and it writes no page. What the page shows is read here, each time it is drawn, and only as far as the
//! person lets the agent read. The page itself is one fixed file of ours (`page.html`), which reaches nothing but this
//! door. A person can try other values on it. Nothing there accepts a change: that stays with DNA Calc's own window.
use super::reach::Reach;
use super::tools::{BLIND, ask, cell_text, area_text, reached, sheet_text, uncalled};
use crate::SkinHost;
use calc_doc_model::CellInput;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query;
use calc_skin::{Interest, RawValue, SourceRef, TrialAnswer};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub(super) const ADDRESS: &str = "ui://dnacalc/page";
/// What a host that knows such pages expects them to be.
pub(super) const KIND: &str = "text/html;profile=mcp-app";
const HTML: &str = include_str!("page.html");

const PARTS: usize = 24;
/// Cells on one page.
const CELLS: usize = 2_000;
/// The largest table, and the most points and lines of a chart.
const ROWS: u32 = 200;
const COLUMNS: u32 = 20;
const POINTS: u32 = 500;
const LINES: u32 = 6;

pub(super) fn resource() -> Value {
    json!({
        "uri": ADDRESS, "name": "page", "title": "A page from DNA Calc", "mimeType": KIND,
        "description": "Shows cells of the open workbook, and lets the person try other values.",
    })
}

/// The page's file. It asks for no address on the internet, no camera and nothing else beside the host's own limits.
pub(super) fn contents() -> Value {
    json!({ "contents": [{ "uri": ADDRESS, "mimeType": KIND, "text": HTML, "_meta": { "ui": { "prefersBorder": true } } }] })
}

pub(super) fn tool() -> Value {
    let cell = "One cell with its sheet, such as Loan!B4, or a name for one.";
    let range = "A range with its sheet, such as Loan!A6:C30, or a name for one.";
    json!({
        "name": "show_page",
        "title": "Show a page",
        "description": "Shows the person a small page of this workbook in your own window, where it can show pages: results, tables, a chart, and values they can try, with the workbook's formulas working out the rest. DNA Calc reads the cells and draws them, so name cells and give no numbers. Nothing is written: on the page the person can turn what they tried into a proposal. Without such a window you get the same as text. Use it when looking or trying is better than reading; keep it to what the question needs.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "What the page is about, in a few words." },
                "parts": {
                    "type": "array", "minItems": 1, "maxItems": PARTS, "description": "From top to bottom.",
                    "items": {
                        "type": "object",
                        "description": "Give one of text, value, input, table or chart.",
                        "properties": {
                            "text": { "type": "string", "description": "A sentence or two of yours. No results: those change." },
                            "value": { "type": "string", "description": format!("Shows a result large. {cell}") },
                            "input": { "type": "string", "description": format!("A value the person can change to try. It must hold a value and no formula. {cell}") },
                            "min": { "type": "number", "description": "With max, an input also gets a slider. 4% is 0.04." },
                            "max": { "type": "number" },
                            "step": { "type": "number" },
                            "table": { "type": "string", "description": format!("The first row is its heading. {range}") },
                            "chart": { "type": "string", "description": format!("The first column holds the labels, and each other column is a line. The first row can name them. {range}") },
                            "as": { "type": "string", "enum": ["line", "bar"], "description": "How a chart is drawn: line for what goes on in time, bar for things beside each other." },
                            "label": { "type": "string", "description": "What to call it. Without it, its address." },
                        },
                        "additionalProperties": false,
                    },
                },
                "set": { "type": "object", "description": "Values to begin with instead of the workbook's, such as {\"Loan!B2\": 0.05}." },
            },
            "required": ["title", "parts"], "additionalProperties": false,
        },
        "annotations": { "readOnlyHint": true, "openWorldHint": false },
        "_meta": { "ui": { "resourceUri": ADDRESS } },
    })
}

/// What one cell shows, and its number if it holds one.
#[derive(Clone, Default)]
struct One {
    text: String,
    number: Option<f64>,
}

fn number(value: &RawValue) -> Option<f64> {
    match value {
        RawValue::Number { bits } => Some(f64::from_bits(*bits)),
        _ => None,
    }
}

struct Part<'a> {
    asked: &'a Value,
    kind: &'static str,
    sheet: Sheet,
    area: Area,
    /// More rows are there than are shown.
    more: bool,
}

fn keys(area: Area) -> impl Iterator<Item = Key> {
    let Area(first, last) = area;
    (first.2..=last.2).flat_map(move |row| (first.3..=last.3).map(move |column| Key(first.0, first.1, row, column)))
}

fn part<'a>(host: &SkinHost, reach: &Reach, asked: &'a Value) -> Result<Option<Part<'a>>, String> {
    let kinds = ["text", "value", "input", "table", "chart"];
    let mut given = kinds.into_iter().filter(|kind| asked.get(*kind).is_some());
    let (Some(kind), None) = (given.next(), given.next()) else {
        return Err(format!("Each part needs exactly one of {}.", kinds.join(", ")));
    };
    if kind == "text" {
        return Ok(None);
    }
    let named = asked[kind].as_str();
    let (sheet, mut area) = reached(host, reach, named, None)?;
    let mut more = false;
    if matches!(kind, "value" | "input") {
        if area.0 != area.1 {
            return Err(format!("{} is more than one cell. Show it as a table.", named.unwrap_or_default()));
        }
    } else {
        // Of a whole column, its used part.
        let census = ask(host, query::CensusOf { scope: SourceRef::Cells { sheet, areas: vec![area] } })?.body;
        if let Some(used) = census.sheets.into_iter().find_map(|counted| counted.used) {
            area.1 = Key(area.1.0, area.1.1, used.1.2, used.1.3);
        } else {
            area.1 = area.0;
        }
        let (rows, columns) = if kind == "chart" { (POINTS + 1, LINES + 1) } else { (ROWS, COLUMNS) };
        if area.1.3 - area.0.3 >= columns {
            return Err(format!("{} has more than {columns} columns. Choose the ones that matter.", named.unwrap_or_default()));
        }
        if area.1.2 - area.0.2 >= rows {
            area.1.2 = area.0.2 + rows - 1;
            more = true;
        }
    }
    Ok(Some(Part { asked, kind, sheet, area, more }))
}

/// The values to try: a number as it is, a text as if the person typed it in the cell.
fn given(host: &SkinHost, reach: &Reach, set: &Map<String, Value>) -> Result<Vec<(Key, RawValue)>, String> {
    set.iter().map(|(place, value)| {
        let (_, area) = reached(host, reach, Some(place), None)?;
        if area.0 != area.1 {
            return Err(format!("{place} is more than one cell."));
        }
        Ok((area.0, match value {
            Value::Number(number) => RawValue::Number { bits: number.as_f64().unwrap_or(f64::NAN).to_bits() },
            Value::Bool(value) => RawValue::Logical(*value),
            Value::String(text) => {
                let state = host.state.borrow();
                let read = calc_host::interpret_entry_in(text, Some(&state.session().host().entry_environment())).map_err(|fault| format!("{text}: {fault}"))?;
                match read {
                    None => RawValue::Blank,
                    Some(CellInput::Number(number)) => RawValue::Number { bits: number.get().to_bits() },
                    Some(CellInput::Logical(value)) => RawValue::Logical(value),
                    Some(CellInput::Text(_)) => RawValue::Text(text.encode_utf16().collect()),
                    Some(_) => return Err("Type a value to try, not a formula.".into()),
                }
            }
            Value::Null => RawValue::Blank,
            _ => return Err(format!("Give a number, a text, true or false for {place}.")),
        }))
    }).collect()
}

/// What the page shows, and the same in words.
pub(super) fn show(host: &SkinHost, arguments: &Value) -> Result<(Value, String), String> {
    let reach = Reach::of(host);
    if reach.blind() {
        return Err(format!("{BLIND} So there is nothing you can show on a page."));
    }
    let title = arguments["title"].as_str().map(str::trim).filter(|title| !title.is_empty()).ok_or("Give the page a title.")?;
    let asked = arguments["parts"].as_array().filter(|parts| (1..=PARTS).contains(&parts.len())).ok_or_else(|| format!("Give 1 to {PARTS} parts."))?;
    let parts = asked.iter().map(|one| part(host, &reach, one)).collect::<Result<Vec<_>, _>>()?;
    let count: usize = parts.iter().flatten().map(|part| keys(part.area).count()).sum();
    if count > CELLS {
        return Err(format!("That is more than {CELLS} cells for one page. Show less."));
    }

    let mut cells: HashMap<Key, One> = HashMap::new();
    let mut fixed: Vec<Key> = Vec::new();
    for part in parts.iter().flatten() {
        for cell in ask(host, query::Cells { interest: Interest::Area(part.area) })?.body.cells {
            if cell.input.starts_with('=') {
                fixed.push(cell.at);
            }
            cells.insert(cell.at, One { number: number(&cell.shown.value), text: cell.text.trim().into() });
        }
    }
    let set = arguments["set"].as_object().filter(|set| !set.is_empty());
    if let Some(set) = set {
        let state = given(host, &reach, set)?;
        let results: Vec<Key> = parts.iter().flatten().flat_map(|part| keys(part.area)).collect();
        let calls = reach.0.calls;
        let answers = ask(host, query::TrialsOf { states: vec![state], results: results.clone(), calls, anyway: false })?.body;
        let answers = answers.into_iter().next().ok_or("This takes too long to work out here. Try it in DNA Calc.")?;
        for (at, answer) in results.into_iter().zip(answers) {
            cells.insert(at, match answer {
                TrialAnswer::Shows { value, text } => One { number: number(&value), text: text.trim().into() },
                TrialAnswer::Withheld { reason } => One { number: None, text: format!("Not known: {}", uncalled(reason, calls)) },
            });
        }
    }

    let one = |at: Key| cells.get(&at).cloned().unwrap_or_default();
    let mut words = vec![title.to_owned()];
    let mut shown = Vec::new();
    for (part, asked) in parts.iter().zip(asked) {
        let Some(part) = part else {
            let text = asked["text"].as_str().unwrap_or_default();
            words.push(text.to_owned());
            shown.push(json!({ "kind": "text", "text": text }));
            continue;
        };
        let place = format!("{}!{}", sheet_text(host, part.sheet), area_text(part.area));
        host.agent_got(place.clone());
        let label = part.asked["label"].as_str().map(str::trim).filter(|label| !label.is_empty());
        let Area(first, last) = part.area;
        let mut facts = json!({ "kind": part.kind, "at": place, "label": label.unwrap_or(&place) });
        match part.kind {
            "value" | "input" => {
                let value = one(first);
                words.push(format!("{}: {}{}", label.unwrap_or("Value"), value.text, if label.is_some() { format!(" ({place})") } else { format!(" in {place}") }));
                facts["shows"] = json!(value.text);
                if part.kind == "input" {
                    if fixed.contains(&first) {
                        return Err(format!("{place} holds a formula, so nobody can try another value there. Show it as a value."));
                    }
                    facts["number"] = json!(value.number);
                    for limit in ["min", "max", "step"] {
                        if let Some(number) = part.asked[limit].as_f64() {
                            facts[limit] = json!(number);
                        }
                    }
                }
            }
            "table" => {
                let rows: Vec<Vec<Value>> = (first.2..=last.2).map(|row| (first.3..=last.3).map(|column| {
                    let cell = one(Key(first.0, first.1, row, column));
                    if cell.number.is_some() { json!({ "n": cell.text }) } else { json!(cell.text) }
                }).collect()).collect();
                words.push(format!("{} ({place}):", label.unwrap_or("Table")));
                words.extend((first.2..=last.2).map(|row| {
                    (first.3..=last.3).map(|column| one(Key(first.0, first.1, row, column)).text).collect::<Vec<_>>().join(" | ")
                }));
                facts["rows"] = json!(rows);
            }
            _ => {
                let labels = if first.3 < last.3 { Some(first.3) } else { None };
                let columns: Vec<u32> = (first.3 + u32::from(labels.is_some())..=last.3).collect();
                let named = first.2 < last.2 && columns.iter().all(|column| one(Key(first.0, first.1, first.2, *column)).number.is_none());
                let rows: Vec<u32> = (first.2 + u32::from(named)..=last.2).collect();
                let lines: Vec<Value> = columns.iter().map(|column| {
                    let points: Vec<One> = rows.iter().map(|row| one(Key(first.0, first.1, *row, *column))).collect();
                    json!({
                        "name": if named { one(Key(first.0, first.1, first.2, *column)).text } else { cell_text(Key(first.0, first.1, rows[0], *column)) },
                        "points": points.iter().map(|point| point.number).collect::<Vec<_>>(),
                        "texts": points.iter().map(|point| point.text.clone()).collect::<Vec<_>>(),
                    })
                }).collect();
                if lines.iter().all(|line| line["points"].as_array().is_none_or(|points| points.iter().all(Value::is_null))) {
                    return Err(format!("{place} holds no numbers to draw. Its first column is for the labels."));
                }
                words.push(format!("A chart of {place}, with {} points.", rows.len()));
                facts["as"] = json!(if part.asked["as"] == "bar" { "bar" } else { "line" });
                facts["labels"] = rows.iter().map(|row| labels.map_or_else(|| row.to_string(), |column| one(Key(first.0, first.1, *row, column)).text)).collect();
                facts["lines"] = json!(lines);
            }
        }
        if part.more {
            words.push("More rows follow in the workbook.".into());
            facts["more"] = json!(true);
        }
        shown.push(facts);
    }
    words.push(if set.is_some() { "These are values that were tried. The workbook has not changed." } else { "From the workbook as it is now." }.into());
    Ok((json!({ "title": title, "parts": shown, "trying": set.is_some() }), words.join("\n")))
}

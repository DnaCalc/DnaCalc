//! A page about the workbook in the agent's own window (dc-uzzx8), by the MCP Apps extension of the protocol
//! (<https://modelcontextprotocol.io/extensions/apps>). The agent names cells and says how to show them; it never gives
//! their values, and it writes no page. What the page shows is read here, each time it is drawn, and only as far as the
//! person lets the agent read. The page itself is one fixed file of ours (`page.html`), which reaches nothing but this
//! door. A person can try other values on it. Nothing there accepts a change: that stays with DNA Calc's own window.
//!
//! The same page can stand beside the workbook in DNA Calc instead, which draws it with its own parts. There the person
//! sees all they named, also where the agent may not read: then the agent hears that the page is there and nothing more.
use super::reach::Reach;
use super::tools::{area_text, ask_in, cell_text, reached_in, sheet_in, uncalled};
use crate::{SkinHost, State};
use calc_doc_model::CellInput;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query;
use calc_skin::{AgentAccess, AgentCell, AgentLine, AgentPage, AgentPart, AgentPartBody, AgentRules, AgentTry, Interest, RawValue, SourceRef, TrialAnswer};
use serde_json::{Value, json};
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
        "description": "Shows the person a small page of this workbook: results, tables, a chart, and values they can try, with the workbook's formulas working out the rest. DNA Calc reads the cells and draws them, so name cells and give no numbers. Nothing is written by it. It stands in your own window where that can show pages, and otherwise beside the workbook in DNA Calc; there the person can also ask you about one part, which wait_for_message brings, and you show the page again with that part changed. When you may not read the cells, it is always in DNA Calc: the person sees it and you don't. Use it when looking or trying is better than reading; keep it to what the question needs.",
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
                "window": { "type": "string", "enum": ["yours", "dnacalc"], "description": "Where it stands: in your own window, or beside the workbook in DNA Calc. Without it, in yours if that can show pages." },
            },
            "required": ["title", "parts"], "additionalProperties": false,
        },
        "annotations": { "readOnlyHint": true, "openWorldHint": false },
        "_meta": { "ui": { "resourceUri": ADDRESS } },
    })
}

fn number(value: &RawValue) -> Option<f64> {
    match value {
        RawValue::Number { bits } => Some(f64::from_bits(*bits)),
        _ => None,
    }
}

const KINDS: [&str; 5] = ["text", "value", "input", "table", "chart"];

fn kind(asked: &Value) -> Result<&'static str, String> {
    let mut given = KINDS.into_iter().filter(|kind| asked.get(*kind).is_some());
    match (given.next(), given.next()) {
        (Some(kind), None) => Ok(kind),
        _ => Err(format!("Each part needs exactly one of {}.", KINDS.join(", "))),
    }
}

/// What can be said of the arguments without a look at the workbook.
fn checked(arguments: &Value) -> Result<(&str, &[Value]), String> {
    let title = arguments["title"].as_str().map(str::trim).filter(|title| !title.is_empty()).ok_or("Give the page a title.")?;
    let asked = arguments["parts"].as_array().filter(|parts| (1..=PARTS).contains(&parts.len())).ok_or_else(|| format!("Give 1 to {PARTS} parts."))?;
    asked.iter().try_for_each(|one| kind(one).map(|_| ()))?;
    Ok((title, asked))
}

struct Place {
    sheet: Sheet,
    area: Area,
    /// More rows are there than are shown.
    more: bool,
}

fn keys(area: Area) -> impl Iterator<Item = Key> {
    let Area(first, last) = area;
    (first.2..=last.2).flat_map(move |row| (first.3..=last.3).map(move |column| Key(first.0, first.1, row, column)))
}

fn placed(state: &State, reach: &Reach, asked: &Value) -> Result<Option<Place>, String> {
    let kind = kind(asked)?;
    if kind == "text" {
        return Ok(None);
    }
    let named = asked[kind].as_str();
    let (sheet, mut area) = reached_in(state, reach, named, None)?;
    let mut more = false;
    if matches!(kind, "value" | "input") {
        if area.0 != area.1 {
            return Err(format!("{} is more than one cell. Show it as a table.", named.unwrap_or_default()));
        }
    } else {
        // Of a whole column, its used part.
        let census = ask_in(state, query::CensusOf { scope: SourceRef::Cells { sheet, areas: vec![area] } })?;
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
    Ok(Some(Place { sheet, area, more }))
}

/// A value to try: a number as it is, a text as if the person typed it in the cell.
fn entry(state: &State, reach: &Reach, place: &str, value: &Value) -> Result<(Key, RawValue), String> {
    let (_, area) = reached_in(state, reach, Some(place), None)?;
    if area.0 != area.1 {
        return Err(format!("{place} is more than one cell."));
    }
    Ok((area.0, match value {
        Value::Number(number) => RawValue::Number { bits: number.as_f64().unwrap_or(f64::NAN).to_bits() },
        Value::Bool(value) => RawValue::Logical(*value),
        Value::String(text) => {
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
}

/// A value to try as a person would type it.
fn typed(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(value) => if *value { "TRUE" } else { "FALSE" }.into(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

/// The page with what it shows now, and why some of it can't be shown. Only an agent that may read hears the reason.
fn draw(state: &State, reach: &Reach, number_of_it: u64, arguments: &Value, tried: Option<&[(String, String)]>) -> Result<(AgentPage, Option<String>), String> {
    let (title, asked) = checked(arguments)?;
    let mut fault: Option<String> = None;
    let mut note = |reason: String| -> String {
        fault.get_or_insert_with(|| reason.clone());
        reason
    };
    let mut places: Vec<Result<Option<Place>, String>> = asked.iter().map(|one| placed(state, reach, one)).collect();
    let mut count = 0;
    for place in &mut places {
        if let Ok(Some(own)) = place {
            count += keys(own.area).count();
            if count > CELLS {
                *place = Err(format!("That is more than {CELLS} cells for one page. Show less."));
            }
        }
    }
    let areas: Vec<Area> = places.iter().flatten().flatten().map(|place| place.area).collect();

    let mut cells: HashMap<Key, AgentCell> = HashMap::new();
    let mut fixed: Vec<Key> = Vec::new();
    for area in &areas {
        for cell in ask_in(state, query::Cells { interest: Interest::Area(*area) })?.cells {
            if cell.input.starts_with('=') {
                fixed.push(cell.at);
            }
            cells.insert(cell.at, AgentCell { number: number(&cell.shown.value), text: cell.text.trim().into() });
        }
    }
    let set: Vec<(String, Value)> = match tried {
        Some(tried) => tried.iter().map(|(place, text)| (place.clone(), Value::String(text.clone()))).collect(),
        None => arguments["set"].as_object().into_iter().flatten().map(|(place, value)| (place.clone(), value.clone())).collect(),
    };
    let whole = |at: Key| format!("{}!{}", sheet_in(state, Sheet(at.0, at.1)), cell_text(at));
    let mut trying = Vec::new();
    let mut trouble = None;
    if !set.is_empty() {
        let worked = set.iter().map(|(place, value)| {
            let (at, raw) = entry(state, reach, place, value)?;
            trying.push(AgentTry { place: whole(at), at, entry: typed(value) });
            Ok((at, raw))
        }).collect::<Result<Vec<_>, String>>().and_then(|values| {
            let results: Vec<Key> = areas.iter().flat_map(|area| keys(*area)).collect();
            let calls = reach.0.calls;
            let answers = ask_in(state, query::TrialsOf { states: vec![values], results: results.clone(), calls, anyway: false })?;
            let answers = answers.into_iter().next().ok_or("This takes too long to work out here. Try it in DNA Calc.")?;
            for (at, answer) in results.into_iter().zip(answers) {
                cells.insert(at, match answer {
                    TrialAnswer::Shows { value, text } => AgentCell { number: number(&value), text: text.trim().into() },
                    TrialAnswer::Withheld { reason } => AgentCell { number: None, text: format!("Not known: {}", uncalled(reason, calls)) },
                });
            }
            Ok(())
        });
        trouble = worked.err().map(&mut note);
    }

    let one = |at: Key| cells.get(&at).cloned().unwrap_or_default();
    let parts = places.into_iter().zip(asked).map(|(place, asked)| {
        let label = asked["label"].as_str().map(str::trim).filter(|label| !label.is_empty());
        let kind = kind(asked).unwrap_or("text");
        let named = asked[kind].as_str().unwrap_or_default();
        let missing = |reason: String| AgentPart {
            label: label.unwrap_or(named).into(), place: named.into(), area: None, more: false, body: AgentPartBody::Missing { reason },
        };
        let place = match place {
            Err(reason) => return missing(note(reason)),
            Ok(None) => return AgentPart { label: String::new(), place: String::new(), area: None, more: false, body: AgentPartBody::Text { text: named.into() } },
            Ok(Some(place)) => place,
        };
        let text = format!("{}!{}", sheet_in(state, place.sheet), area_text(place.area));
        let Area(first, last) = place.area;
        let at = |row: u32, column: u32| one(Key(first.0, first.1, row, column));
        let body = match kind {
            "value" => AgentPartBody::Value { cell: one(first) },
            "input" if fixed.contains(&first) => return missing(note(format!("{text} holds a formula, so nobody can try another value there. Show it as a value."))),
            "input" => AgentPartBody::Input { cell: one(first), min: asked["min"].as_f64(), max: asked["max"].as_f64(), step: asked["step"].as_f64() },
            "table" => AgentPartBody::Table { rows: (first.2..=last.2).map(|row| (first.3..=last.3).map(|column| at(row, column)).collect()).collect() },
            _ => {
                let labels = (first.3 < last.3).then_some(first.3);
                let columns: Vec<u32> = (first.3 + u32::from(labels.is_some())..=last.3).collect();
                let heads = first.2 < last.2 && columns.iter().all(|column| at(first.2, *column).number.is_none());
                let rows: Vec<u32> = (first.2 + u32::from(heads)..=last.2).collect();
                let lines: Vec<AgentLine> = columns.iter().map(|column| AgentLine {
                    name: if heads { at(first.2, *column).text } else { cell_text(Key(first.0, first.1, rows[0], *column)) },
                    points: rows.iter().map(|row| at(*row, *column)).collect(),
                }).collect();
                if lines.iter().flat_map(|line| &line.points).all(|point| point.number.is_none()) {
                    return missing(note(format!("{text} holds no numbers to draw. Its first column is for the labels.")));
                }
                AgentPartBody::Chart {
                    bars: asked["as"] == "bar",
                    labels: rows.iter().map(|row| labels.map_or_else(|| row.to_string(), |column| at(*row, column).text)).collect(),
                    lines,
                }
            }
        };
        AgentPart { label: label.map_or_else(|| text.clone(), str::to_owned), place: text, area: Some(place.area), more: place.more, body }
    }).collect();
    Ok((AgentPage { number: number_of_it, title: title.into(), parts, tried: trying, trouble }, fault))
}

/// The page for the agent's own window, and the same in words.
fn told(host: &SkinHost, page: &AgentPage) -> (Value, String) {
    let mut words = vec![page.title.clone()];
    let shown: Vec<Value> = page.parts.iter().map(|part| {
        if let AgentPartBody::Text { text } = &part.body {
            words.push(text.clone());
            return json!({ "kind": "text", "text": text });
        }
        host.agent_got(part.place.clone());
        let named = part.label != part.place;
        let called = |plain: &str| if named { format!("{} ({})", part.label, part.place) } else { format!("{plain} in {}", part.place) };
        let mut facts = json!({ "at": part.place, "label": part.label });
        match &part.body {
            AgentPartBody::Value { cell } => {
                words.push(format!("{}: {}", called("Value"), cell.text));
                facts["kind"] = json!("value");
                facts["shows"] = json!(cell.text);
            }
            AgentPartBody::Input { cell, min, max, step } => {
                words.push(format!("{}: {}", called("Value"), cell.text));
                facts["kind"] = json!("input");
                facts["shows"] = json!(cell.text);
                facts["number"] = json!(cell.number);
                for (limit, number) in [("min", min), ("max", max), ("step", step)] {
                    if let Some(number) = number {
                        facts[limit] = json!(number);
                    }
                }
            }
            AgentPartBody::Table { rows } => {
                words.push(format!("{}:", called("Table")));
                words.extend(rows.iter().map(|row| row.iter().map(|cell| cell.text.as_str()).collect::<Vec<_>>().join(" | ")));
                facts["kind"] = json!("table");
                facts["rows"] = rows.iter().map(|row| row.iter()
                    .map(|cell| if cell.number.is_some() { json!({ "n": cell.text }) } else { json!(cell.text) }).collect::<Value>()).collect();
            }
            AgentPartBody::Chart { bars, labels, lines } => {
                words.push(format!("A chart of {}, with {} points.", part.place, labels.len()));
                facts["kind"] = json!("chart");
                facts["as"] = json!(if *bars { "bar" } else { "line" });
                facts["labels"] = json!(labels);
                facts["lines"] = lines.iter().map(|line| json!({
                    "name": line.name,
                    "points": line.points.iter().map(|point| point.number).collect::<Vec<_>>(),
                    "texts": line.points.iter().map(|point| point.text.as_str()).collect::<Vec<_>>(),
                })).collect();
            }
            AgentPartBody::Text { .. } | AgentPartBody::Missing { .. } => {}
        }
        if part.more {
            words.push("More rows follow in the workbook.".into());
            facts["more"] = json!(true);
        }
        facts
    }).collect();
    let trying = !page.tried.is_empty();
    words.push(if trying { "These are values that were tried. The workbook has not changed." } else { "From the workbook as it is now." }.into());
    (json!({ "title": page.title, "parts": shown, "trying": trying }), words.join("\n"))
}

pub(super) fn call(host: &SkinHost, arguments: &Value) -> Result<(Value, String), String> {
    let (title, _) = checked(arguments)?;
    let reach = Reach::of(host);
    let blind = reach.blind();
    let beside = match arguments["window"].as_str() {
        _ if blind => true,
        Some(window) => window == "dnacalc",
        None => !host.state.borrow().chat.pages,
    };
    let drawn = if blind { None } else {
        let (page, fault) = draw(&host.state.borrow(), &reach, 0, arguments, None)?;
        if let Some(fault) = fault {
            return Err(fault);
        }
        Some(page)
    };
    if !beside && let Some(page) = &drawn {
        return Ok(told(host, page));
    }
    {
        let mut state = host.state.borrow_mut();
        state.chat.last += 1;
        state.chat.page = Some((state.chat.last, arguments.clone()));
        state.proposal_revision += 1;
    }
    let place = "The page stands beside the workbook in DNA Calc.";
    let words = match &drawn {
        Some(page) => format!("{place} It shows:\n{}", told(host, page).1),
        None => format!("{place} You may not read what it shows, so ask the person."),
    };
    Ok((json!({ "title": title, "beside_the_workbook": true }), words))
}

/// The page beside the workbook, which the person sees whole, whatever the agent may read.
pub(super) fn beside(state: &State, tried: Option<&[(String, String)]>) -> Option<AgentPage> {
    let (number, arguments) = state.chat.page.as_ref()?;
    let reach = Reach(AgentRules { access: AgentAccess::Workbook, calls: state.chat.rules.calls });
    draw(state, &reach, *number, arguments, tried).ok().map(|(page, _)| page)
}

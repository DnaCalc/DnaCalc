//! What a view can read of the workbook, by name, as the host answers it.

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, Query};
use calc_skin::*;
use calc_skin_host::{Connection, SkinHost};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const BUDGET: Budget = Budget {
    cells: 4096,
    nodes: 4096,
    edges: 4096,
    bytes: 4 << 20,
    millis: 10_000,
};

/// The cells read of every sheet: those the steps name, and where they push them.
const ROWS: u32 = 16;
const COLUMNS: u32 = 10;

pub fn sheets(port: &Connection) -> Result<Vec<Sheet>, Refusal> {
    let summary = ask(port, query::Summary)?;
    Ok(summary
        .sheets
        .into_iter()
        .filter(|sheet| sheet.worksheet)
        .map(|sheet| sheet.sheet)
        .collect())
}

pub fn ask<Q: Query>(port: &Connection, query: Q) -> Result<Q::Answer, Refusal> {
    let answer = port.ask(query.request(), BUDGET)?;
    Q::decode(answer)
        .map(|answer| answer.body)
        .map_err(|why| Refusal::Transport(format!("{why:?}")))
}

pub fn shown(sheet: Sheet) -> Area {
    Area(
        Key(sheet.0, sheet.1, 1, 1),
        Key(sheet.0, sheet.1, ROWS, COLUMNS),
    )
}

/// The queries whose answers are the workbook, with a name for each.
pub fn queries(sheets: &[Sheet]) -> Vec<(String, WorkbookQuery)> {
    let mut queries = vec![
        ("workbook".to_owned(), WorkbookQuery::Summary),
        (
            "names and tables".to_owned(),
            WorkbookQuery::Inventory {
                kinds: vec![InventoryKind::Names, InventoryKind::Tables],
            },
        ),
    ];
    for (place, sheet) in sheets.iter().enumerate() {
        let sheet = *sheet;
        queries.extend([
            (
                format!("cells of sheet {}", place + 1),
                WorkbookQuery::Cells {
                    interest: Interest::Area(shown(sheet)),
                },
            ),
            (
                format!("rows and columns of sheet {}", place + 1),
                WorkbookQuery::Geometry { sheet },
            ),
            (
                format!("rules of sheet {}", place + 1),
                WorkbookQuery::ConditionalRules { sheet },
            ),
        ]);
    }
    queries
}

/// Takes out of an answer what is no part of the workbook's content.
pub fn content(name: &str, mut body: Value) -> Value {
    if name == "workbook"
        && let Some(fields) = body.as_object_mut()
    {
        for field in [
            "edited",
            "layout_edited",
            "pending_proposals",
            "capabilities",
            "calculation",
        ] {
            fields.remove(field);
        }
    }
    unstamped(&mut body);
    body
}

/// Takes out which calculation made or outdated a value: a later one may give the same.
fn unstamped(body: &mut Value) {
    match body {
        Value::Object(fields) => {
            for (state, stamp) in [("Calculated", "calc"), ("Stale", "since")] {
                if let Some(Value::Object(inner)) = fields.get_mut(state) {
                    inner.remove(stamp);
                }
            }
            fields.values_mut().for_each(unstamped);
        }
        Value::Array(items) => items.iter_mut().for_each(unstamped),
        _ => {}
    }
}

/// The workbook as a view reads it now.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub answers: BTreeMap<String, Value>,
    pub sheets: Vec<Sheet>,
    pub model: Revision,
    pub depth: usize,
    pub manual: bool,
}

impl State {
    pub fn read(port: &Connection) -> Result<Self, Refusal> {
        let summary = port.ask(WorkbookQuery::Summary, BUDGET)?;
        let manual = summary.body["calculation"] == "Manual";
        let sheets = sheets(port)?;
        let mut answers = BTreeMap::new();
        for (name, query) in queries(&sheets) {
            let body = match port.ask(query, BUDGET) {
                Ok(answer) => content(&name, answer.body),
                Err(refusal) => Value::String(format!("{refusal:?}")),
            };
            answers.insert(name, body);
        }
        let history = ask(port, query::History)?;
        Ok(State {
            answers,
            sheets,
            model: summary.stamp.model,
            depth: history.undo_depth as usize,
            manual,
        })
    }

    /// The answers without the values that an edit taken back need not restore: under manual calculation those
    /// of formulas, which wait for F9, and always those of a circular reference, which depend on what was
    /// calculated before. That such a cell shows something at all is kept.
    fn without_passing_values(&self, manual: bool) -> State {
        let mut state = self.clone();
        for cell in state
            .answers
            .values_mut()
            .filter_map(|answer| answer.get_mut("cells")?.as_array_mut())
            .flatten()
        {
            let kind = kind_of_value(cell);
            let circular = kind == "Stale CircularHold";
            if !circular && (!manual || kind == "Empty" || kind == "Literal") {
                continue;
            }
            let blank = cell["text"].as_str().is_none_or(str::is_empty);
            if let Some(fields) = cell.as_object_mut() {
                for field in ["general_number", "text", "spill"] {
                    fields.remove(field);
                }
                fields.insert(
                    "shown".to_owned(),
                    if circular && !manual {
                        json!({"blank": blank})
                    } else {
                        Value::Null
                    },
                );
            }
        }
        state
    }

    /// What differs in `other` once an edit was taken back or done again.
    pub fn difference_of_edit(&self, other: &State) -> Option<String> {
        let manual = self.manual || other.manual;
        self.without_passing_values(manual)
            .difference(&other.without_passing_values(manual))
    }

    /// What differs in `other`, the first place first; `None` when both show the same workbook.
    pub fn difference(&self, other: &State) -> Option<String> {
        let names = self.answers.keys().chain(other.answers.keys());
        names.into_iter().find_map(|name| {
            let (a, b) = (self.answers.get(name), other.answers.get(name));
            let none = Value::Null;
            differs(a.unwrap_or(&none), b.unwrap_or(&none)).map(|what| format!("{name}{what}"))
        })
    }
}

/// How a cell got its value, in a word or two: `Literal`, `Stale CircularHold`, `no cell`.
fn kind_of_value(cell: &Value) -> String {
    match &cell["shown"]["provenance"] {
        Value::String(kind) => kind.clone(),
        Value::Object(fields) => {
            let (kind, inner) = fields
                .iter()
                .next()
                .map_or(("", &Value::Null), |(kind, inner)| (kind.as_str(), inner));
            format!("{kind} {}", inner["cause"].as_str().unwrap_or_default())
                .trim_end()
                .to_owned()
        }
        _ if cell.is_null() => "no cell".to_owned(),
        _ => "value".to_owned(),
    }
}

/// Where two answers differ, and how.
pub fn differs(a: &Value, b: &Value) -> Option<String> {
    match (a, b) {
        _ if a == b => None,
        (Value::Object(x), Value::Object(y)) => {
            let none = Value::Null;
            x.keys()
                .chain(y.keys().filter(|key| !x.contains_key(*key)))
                .find_map(|key| {
                    let inner = differs(x.get(key).unwrap_or(&none), y.get(key).unwrap_or(&none))?;
                    Some(format!(".{key}{inner}"))
                })
        }
        (Value::Array(x), Value::Array(y))
            if x.iter().chain(y).all(|item| item.get("at").is_some()) =>
        {
            let none = Value::Null;
            let find =
                |list: &[Value], at: &Value| list.iter().find(|item| item["at"] == *at).cloned();
            x.iter().chain(y).map(|item| &item["at"]).find_map(|at| {
                let (x, y) = (
                    find(x, at).unwrap_or(none.clone()),
                    find(y, at).unwrap_or(none.clone()),
                );
                let inner = differs(&x, &y)?;
                let (from, to) = (kind_of_value(&x), kind_of_value(&y));
                Some(if from == to {
                    format!(" {from}{inner} at {at}")
                } else {
                    format!(" {from} to {to}: {x} became {y}")
                })
            })
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x
            .iter()
            .zip(y)
            .enumerate()
            .find_map(|(at, (x, y))| Some(format!("[{at}]{}", differs(x, y)?))),
        _ => {
            let short = |value: &Value| value.to_string().chars().take(400).collect::<String>();
            Some(format!(": {} became {}", short(a), short(b)))
        }
    }
}

/// Lets the host finish its calculation.
pub fn settle(host: &SkinHost) {
    for _ in 0..10_000 {
        if !host.advance() {
            break;
        }
    }
}

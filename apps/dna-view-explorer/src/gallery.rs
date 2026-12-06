//! The Formula Gallery and Hall of Shame (dc-z5s6h) over `docs/fun/formula-gallery.json`.
//!
//! Every plate's result shown here is what the engine answered through the formula port; the
//! recorded Excel answer sits beside it and is never used as the result. [`judge`] is the one
//! comparison, used by the view and by the native regression test over all plates.

use calc_skin::{FormulaAnswer, RawValue, Refusal, TrialCell, TrialValue};
use serde_json::Value;

// include_bytes!, not include_str!: the portable-package scan allows only the former.
const DATA: &[u8] = include_bytes!("../../../docs/fun/formula-gallery.json");

/// Excel's recorded answer to one cell.
#[derive(Clone, Debug, PartialEq)]
pub enum Recorded {
    Number(f64),
    Text(String),
    Boolean(bool),
    Error(String),
}

impl Recorded {
    fn show(&self) -> String {
        match self {
            Recorded::Number(n) => format!("{n}"),
            Recorded::Text(t) => t.clone(),
            Recorded::Boolean(b) => if *b { "TRUE" } else { "FALSE" }.into(),
            Recorded::Error(code) => code.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plate {
    pub id: String,
    pub title: String,
    pub category: String,
    pub formula: String,
    pub placard: String,
    pub try_changing: String,
    /// Excel's answer as a matrix: one cell for a scalar.
    pub excel: Vec<Vec<Recorded>>,
    pub spill: bool,
}

#[derive(Clone, Debug)]
pub struct Category {
    pub id: String,
    pub title: String,
    pub blurb: String,
}

/// The engine's answer against Excel's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Match,
    /// What the engine showed instead.
    Mismatch(String),
    Refused(String),
}

fn text_of(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

fn recorded(value: &Value) -> Recorded {
    match value {
        Value::Number(n) => Recorded::Number(n.as_f64().unwrap_or(f64::NAN)),
        Value::Bool(b) => Recorded::Boolean(*b),
        other => Recorded::Text(other.as_str().unwrap_or_default().to_owned()),
    }
}

fn scalar(excel: &Value) -> Recorded {
    match excel["type"].as_str() {
        Some("number") => match excel["bits"].as_str().and_then(|b| u64::from_str_radix(b, 16).ok()) {
            Some(bits) => Recorded::Number(f64::from_bits(bits)),
            None => recorded(&excel["value"]),
        },
        Some("boolean") => recorded(&excel["value"]),
        Some("error") => Recorded::Error(text_of(excel, "code")),
        _ => Recorded::Text(text_of(excel, "value")),
    }
}

fn plate(value: &Value) -> Plate {
    let excel = &value["excel"];
    let (cells, spill) = match excel["spill"]["values"].as_array() {
        Some(rows) => (
            rows.iter()
                .map(|row| row.as_array().map(|r| r.iter().map(recorded).collect()).unwrap_or_default())
                .collect(),
            true,
        ),
        None => (vec![vec![scalar(excel)]], false),
    };
    Plate {
        id: text_of(value, "id"),
        title: text_of(value, "title"),
        category: text_of(value, "category"),
        formula: text_of(value, "formula"),
        placard: text_of(value, "placard"),
        try_changing: text_of(value, "try_changing"),
        excel: cells,
        spill,
    }
}

fn data() -> Value {
    serde_json::from_slice(DATA).expect("docs/fun/formula-gallery.json parses")
}

pub fn categories() -> Vec<Category> {
    data()["categories"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|c| Category { id: text_of(c, "id"), title: text_of(c, "title"), blurb: text_of(c, "blurb") })
                .collect()
        })
        .unwrap_or_default()
}

/// One "Start here" step: a formula, what to notice and one thing to try (fxi1 pick 4). They sit
/// under their own top-level key, `start`, so the plate check against Excel stays over `plates`.
#[derive(Clone, Debug, PartialEq)]
pub struct Starter {
    pub title: String,
    pub formula: String,
    pub notice: String,
    pub try_this: String,
    /// The view the step opens on (`look` for Look closer).
    pub opens: String,
}

pub fn starters() -> Vec<Starter> {
    data()["start"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|s| Starter {
                    title: text_of(s, "title"),
                    formula: text_of(s, "formula"),
                    notice: text_of(s, "notice"),
                    try_this: text_of(s, "try"),
                    opens: text_of(s, "opens"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The room a plate category is published as: `/onecalc/gallery/<id>/`.
pub fn room_route(category: &str) -> String {
    format!("/onecalc/gallery/{category}/")
}

pub fn plates() -> Vec<Plate> {
    data()["plates"].as_array().map(|list| list.iter().map(plate).collect()).unwrap_or_default()
}

fn cell_matches(recorded: &Recorded, cell: &TrialCell) -> bool {
    match (recorded, &cell.raw) {
        // Numbers by bits.
        (Recorded::Number(n), RawValue::Number { bits }) => n.to_bits() == *bits,
        (Recorded::Text(t), RawValue::Text(units)) => t.encode_utf16().eq(units.iter().copied()),
        (Recorded::Text(t), RawValue::Blank) => t.is_empty(),
        (Recorded::Boolean(a), RawValue::Logical(b)) => a == b,
        (Recorded::Error(a), RawValue::Error(b)) => a == b,
        _ => false,
    }
}

fn describe(cell: &TrialCell) -> String {
    match &cell.raw {
        RawValue::Number { bits } => format!("{} (bits {bits:016x})", cell.formatted),
        _ => cell.formatted.clone(),
    }
}

/// The verdict on one plate: numbers by bits, text, logicals and error codes exactly, a spill by
/// shape and every cell. A refusal is a failure, never a pass.
pub fn judge(plate: &Plate, answer: &Result<FormulaAnswer, Refusal>) -> Verdict {
    let shown = match answer {
        Ok(FormulaAnswer::Evaluated(shown)) => shown,
        Ok(other) => return Verdict::Mismatch(format!("unexpected reply {other:?}")),
        Err(refusal) => return Verdict::Refused(crate::refusal_reason(refusal)),
    };
    let cells: Vec<Vec<&TrialCell>> = match &shown.value {
        TrialValue::Scalar(cell) => vec![vec![cell]],
        TrialValue::Array { cells, .. } => cells.iter().map(|row| row.iter().collect()).collect(),
    };
    let same_shape = cells.len() == plate.excel.len()
        && cells.iter().zip(&plate.excel).all(|(a, b)| a.len() == b.len());
    if !same_shape {
        let columns = cells.first().map_or(0, Vec::len);
        return Verdict::Mismatch(format!("{} rows by {columns} columns", cells.len()));
    }
    for (actual_row, excel_row) in cells.iter().zip(&plate.excel) {
        for (cell, excel) in actual_row.iter().zip(excel_row) {
            if !cell_matches(excel, cell) {
                return Verdict::Mismatch(format!("{} where Excel gives {}", describe(cell), excel.show()));
            }
        }
    }
    Verdict::Match
}

/// The recorded answer as text lines, one per row.
pub fn recorded_text(plate: &Plate) -> String {
    plate
        .excel
        .iter()
        .map(|row| row.iter().map(Recorded::show).collect::<Vec<_>>().join("\t"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The engine's answer as text lines, for art plates in a fixed-width font.
pub fn answer_text(answer: &FormulaAnswer) -> String {
    let FormulaAnswer::Evaluated(shown) = answer else { return String::new() };
    match &shown.value {
        TrialValue::Scalar(cell) => cell.formatted.clone(),
        TrialValue::Array { cells, .. } => cells
            .iter()
            .map(|row| row.iter().map(|c| c.formatted.clone()).collect::<Vec<_>>().join("\t"))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

pub fn is_art(plate: &Plate) -> bool {
    plate.category == "art"
}

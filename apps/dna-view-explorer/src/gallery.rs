//! The Formula Gallery and Hall of Shame (dc-z5s6h) over `docs/fun/formula-gallery.json`.
//!
//! Every plate's result shown here is what the engine answered through the formula port; the
//! recorded Excel answer sits beside it and is never used as the result. [`judge`] is the one
//! comparison, used by the view and by the native regression test over all plates.

use calc_skin::{FormulaAnswer, RawValue, Refusal, TrialCell, TrialValue};
use leptos::prelude::*;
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

/// What the engine answered for one plate and how it compares with Excel.
#[derive(Clone, Debug)]
struct Outcome {
    verdict: Verdict,
    answer: Option<FormulaAnswer>,
}

fn verdict_line(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Match => "Matches Excel".into(),
        Verdict::Mismatch(shown) => format!("Differs from Excel: {shown}"),
        Verdict::Refused(reason) => format!("Refused, counted as a failure: {reason}"),
    }
}

fn evaluate(port: &crate::tools::Port, plate: &Plate, done: impl FnOnce(Outcome) + 'static) {
    let trial = calc_skin::Trial { formula: plate.formula.clone(), ..Default::default() };
    let plate = plate.clone();
    port.with_value(|port| {
        port.ask(
            calc_skin::FormulaQuery::EvaluateUnpinned(trial),
            Box::new(move |answer| {
                let verdict = judge(&plate, &answer);
                done(Outcome { verdict, answer: answer.ok() });
            }),
        )
    });
}

/// The Gallery tool: categories and plates, each with the engine's result beside Excel's.
#[component]
pub(crate) fn Gallery(port: crate::tools::Port, open: Callback<calc_skin::Trial>) -> impl IntoView {
    let plates = StoredValue::new(plates());
    let outcomes = RwSignal::new(std::collections::BTreeMap::<String, Outcome>::new());
    let prompt = RwSignal::new(String::new());
    let summary = move || {
        let total = plates.with_value(Vec::len);
        outcomes.with(|map| {
            let matched = map.values().filter(|o| o.verdict == Verdict::Match).count();
            if map.is_empty() {
                format!("{total} plates; none shown yet")
            } else {
                format!("{matched} of {} shown match Excel; {} of {total} plates not yet shown", map.len(), total - map.len())
            }
        })
    };
    let show = move |plate: Plate| {
        let id = plate.id.clone();
        evaluate(&port, &plate, move |outcome| {
            let _ = outcomes.try_update(|map| {
                map.insert(id, outcome);
            });
        });
    };
    let show_all = move |_| {
        for plate in plates.get_value() {
            show(plate);
        }
    };
    let plate_view = move |plate: Plate| {
        let id = plate.id.clone();
        let art = is_art(&plate);
        let recorded_answer = recorded_text(&plate);
        let run = {
            let plate = plate.clone();
            move |_| {
                prompt.set(String::new());
                open.run(calc_skin::Trial { formula: plate.formula.clone(), ..Default::default() });
            }
        };
        let brk = {
            let plate = plate.clone();
            move |_| {
                prompt.set(format!("{}: {}", plate.title, plate.try_changing));
                open.run(calc_skin::Trial { formula: plate.formula.clone(), ..Default::default() });
            }
        };
        let evaluate_one = {
            let plate = plate.clone();
            move |_| show(plate.clone())
        };
        let engine = {
            let id = id.clone();
            move || {
                outcomes.with(|map| {
                    map.get(&id).map(|outcome| {
                        let line = verdict_line(&outcome.verdict);
                        let result = outcome.answer.as_ref().map(answer_text).unwrap_or_default();
                        let class = if art { "dna-fe-gallery-art" } else { "dna-fe-gallery-result" };
                        view! {
                            <p data-gallery="verdict">{line}</p>
                            <pre class=class data-gallery="engine">{result}</pre>
                        }
                    })
                })
            }
        };
        let class = if art { "dna-fe-gallery-art" } else { "dna-fe-gallery-result" };
        view! {
            <li class="dna-fe-gallery-plate" data-gallery-plate=id.clone()>
                <h4>{plate.title.clone()}</h4>
                <code>{plate.formula.clone()}</code>
                <p>{plate.placard.clone()}</p>
                <div class="dna-fe-actions">
                    <button type="button" data-gallery="show" on:click=evaluate_one>"Show engine result"</button>
                    <button type="button" data-gallery="run" on:click=run>"Run it"</button>
                    <button type="button" data-gallery="break" on:click=brk>"Break it"</button>
                </div>
                {engine}
                <p>"Excel recorded:"</p>
                <pre class=class data-gallery="excel">{recorded_answer}</pre>
            </li>
        }
    };
    let sections = categories()
        .into_iter()
        .map(|category| {
            let shame = category.id == "hall-of-shame";
            let list = plates
                .get_value()
                .into_iter()
                .filter(|plate| plate.category == category.id)
                .map(plate_view)
                .collect_view();
            let class = if shame { "dna-fe-gallery-category dna-fe-hall-of-shame" } else { "dna-fe-gallery-category" };
            view! {
                <section class=class data-gallery-category=category.id.clone()>
                    <h3>{category.title.clone()}</h3>
                    <p>{category.blurb.clone()}</p>
                    <ul class="dna-fe-gallery-list">{list}</ul>
                </section>
            }
        })
        .collect_view();
    view! {
        <section class="dna-fe-section" aria-labelledby="dna-fe-gallery-heading" data-skin0="gallery">
            <h2 id="dna-fe-gallery-heading">"Formula Gallery and Hall of Shame"</h2>
            <div class="dna-fe-actions">
                <button type="button" data-gallery="show-all" on:click=show_all>"Show every plate"</button>
            </div>
            <p aria-live="polite" data-gallery="summary">{summary}</p>
            <p data-gallery="prompt">{move || prompt.get()}</p>
            {sections}
        </section>
    }
}

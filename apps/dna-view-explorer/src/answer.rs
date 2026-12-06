//! The answer line under the formula (fxi1 picks 5, 6, 11): the value, its type and its state,
//! markers for settings that change it, and the words for each state (a syntax problem, `#NAME?`
//! and a workbook refusal are three different states).

use crate::{Bench, SLOW_MS, refusal_reason};
use calc_formula_kernel::assist;
use calc_skin::{
    ArrayPosition, CalcMode, FormulaAnswer, Provenance, RawValue, Refusal, Shown, TestInput,
    TrialCell, TrialValue,
};
use dna_kit::DataFrame;
use dna_skin_runtime::Live;
use leptos::prelude::*;

/// What an Excel error value means, in a few words.
pub(crate) fn error_meaning(code: &str) -> &'static str {
    match code {
        "#DIV/0!" => "division by zero",
        "#N/A" => "no value is available",
        "#NAME?" => "a name or function Excel does not know",
        "#NULL!" => "two ranges that do not meet",
        "#NUM!" => "a number out of range",
        "#REF!" => "a reference that is not valid",
        "#VALUE!" => "a value of the wrong type",
        "#SPILL!" => "an array that cannot spill",
        "#CALC!" => "a calculation Excel cannot do, such as an empty array",
        "#FIELD!" => "a field the value does not have",
        "#BLOCKED!" => "a feature that is blocked",
        "#CONNECT!" => "a connection that failed",
        "#BUSY!" => "a value still being fetched",
        "#UNKNOWN!" => "a value of an unknown type",
        "#GETTING_DATA" => "a value still being fetched",
        _ => "an error value",
    }
}

fn kind_of(raw: &RawValue) -> &'static str {
    match raw {
        RawValue::Number { .. } => "Number",
        RawValue::Text(_) => "Text",
        RawValue::Logical(_) => "Logical",
        RawValue::Error(_) => "Error",
        RawValue::Blank => "Blank",
        RawValue::Other { .. } => "Value",
    }
}

/// The names the formula reads that have no input yet (identifiers, not functions or cells).
pub(crate) fn names_without_value(formula: &str, inputs: &[TestInput]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for run in assist::highlight(formula) {
        if run.role == assist::TokenRole::Name
            && !inputs.iter().any(|i| i.name.trim().eq_ignore_ascii_case(&run.text))
            && !names.iter().any(|n| n.eq_ignore_ascii_case(&run.text))
        {
            names.push(run.text.clone());
        }
    }
    names
}

/// The shown result inside an answer.
fn shown_of(answer: &FormulaAnswer) -> Option<&Shown<TrialValue>> {
    match answer {
        FormulaAnswer::Evaluated(shown)
        | FormulaAnswer::Conditional { result: shown, .. }
        | FormulaAnswer::Traced { result: shown, .. } => Some(shown),
        _ => None,
    }
}

/// The answer line, and the array frame under it for an array.
pub(crate) fn line(
    bench: Bench,
    page: Callback<ArrayPosition>,
    auto_waiting: RwSignal<bool>,
) -> impl IntoView {
    let Bench {
        result,
        last,
        last_formula,
        formula,
        mode,
        paused,
        elapsed,
        inputs,
        ..
    } = bench;
    // The live answer, or the last one kept while an edit is pending.
    let shown = move || {
        let live = result.with(|state| state.live().clone());
        match live {
            Live::Ready(_) | Live::Refused(_) => (live, false),
            _ => (last.get(), !matches!(last.get(), Live::Idle)),
        }
    };
    let state_words = move || {
        let pending = !matches!(result.with(|s| s.live().clone()), Live::Ready(_) | Live::Refused(_));
        if formula.with(String::is_empty) {
            return "Type a formula, starting with =".to_owned();
        }
        if bench.guess_held() {
            return "Make your guess to see the answer".to_owned();
        }
        if !pending {
            return match elapsed.get() {
                Some(ms) if ms > SLOW_MS => format!("calculated · {ms:.0} ms (slow)"),
                Some(ms) if ms >= 1.0 => format!("calculated · {ms:.0} ms"),
                _ => "calculated".to_owned(),
            };
        }
        if paused.get() {
            return "Slow formula: Automatic calculation paused. Press Calculate.".to_owned();
        }
        match mode.get() {
            CalcMode::OnEnter => "Formula changed: press Enter or Calculate".to_owned(),
            CalcMode::Auto if auto_waiting.get() => "calculating when you pause…".to_owned(),
            CalcMode::Auto => "Press Calculate to run this formula".to_owned(),
        }
    };
    let body = move || {
        if bench.guess_held() {
            return view! { <p class="fx-held" data-skin0="answer-held">"The answer is held back until you guess."</p> }.into_any();
        }
        let (live, dim) = shown();
        let dim_class = if dim { "fx-answer-body fx-dim" } else { "fx-answer-body" };
        let inner = match live {
            Live::Idle | Live::Loading | Live::Outdated => ().into_any(),
            Live::Refused(Refusal::RequiresWorkbook { reason, .. }) => {
                let text = last_formula.get_untracked();
                view! {
                    <div class="fx-refusal" data-skin0="workbook-required">
                        <p><b>"Needs a workbook. "</b>{reason}</p>
                        <p class="fx-hint">"This page works on values only: no cells, no sheet. A reference, CELL or OFFSET needs a workbook."</p>
                        <div class="fx-row">
                            <button type="button" data-skin0="copy-formula"
                                on:click=move |_| crate::bench::copy_text(&text)>"Copy formula"</button>
                            <a href=calc_skin::site::SitePage::App.url()>"Open DNA Calc"</a>
                        </div>
                    </div>
                }
                .into_any()
            }
            Live::Refused(Refusal::Invalid { reason }) => view! {
                <div class="fx-refusal" data-skin0="syntax">
                    <p><b>"This formula has a problem. "</b>{reason}</p>
                </div>
            }
            .into_any(),
            Live::Refused(Refusal::NotModelled { owner, what }) => view! {
                <div class="fx-refusal" data-skin0="refused">
                    <p><b>"Not available yet. "</b>{what}</p>
                    <p class="fx-hint">{format!("DNA Calc does not calculate this yet ({owner}); it counts as a failure in our measurements.")}</p>
                </div>
            }
            .into_any(),
            Live::Refused(refusal) => {
                let reason = refusal_reason(&refusal);
                view! { <div class="fx-refusal" data-skin0="refused"><p>{reason}</p></div> }.into_any()
            }
            Live::Ready(answer) => match shown_of(&answer) {
                Some(shown) => value_view(bench, shown.clone(), page),
                None => ().into_any(),
            },
        };
        view! { <div class=dim_class>{inner}</div> }.into_any()
    };
    let markers = move || {
        bench
            .markers()
            .into_iter()
            .map(|(key, label)| {
                let reset = format!("Reset: {label}");
                view! {
                    <span class="fx-marker" data-skin0=format!("marker-{key}")>
                        {label}
                        <button type="button" class="fx-reset" aria-label=reset
                            on:click=move |_| match key {
                                "locale" => bench.culture.set("en-US".into()),
                                "date-1904" => bench.date_1904.set(false),
                                _ => bench.legacy.set(false),
                            }>"×"</button>
                    </span>
                }
            })
            .collect_view()
    };
    // Said once per settled answer (the visible line changes while typing; this does not).
    let announcement = move || {
        if bench.guess_held() {
            return String::new();
        }
        match result.with(|s| s.live().clone()) {
            Live::Ready(answer) => match shown_of(&answer).map(|s| s.value.clone()) {
                Some(TrialValue::Scalar(cell)) => {
                    format!("Result {}, {}", cell.formatted, kind_of(&cell.raw).to_lowercase())
                }
                Some(TrialValue::Array { rows, columns, .. }) => {
                    format!("Result: an array of {rows} rows and {columns} columns")
                }
                None => String::new(),
            },
            Live::Refused(refusal) => format!("No result: {}", refusal_reason(&refusal)),
            _ => String::new(),
        }
    };
    let give_value = move || {
        let names = formula.with(|text| inputs.with(|rows| names_without_value(text, rows)));
        let is_name_error = matches!(
            shown().0,
            Live::Ready(ref answer) if shown_of(answer).is_some_and(|s| matches!(&s.value, TrialValue::Scalar(TrialCell { raw: RawValue::Error(code), .. }) if code == "#NAME?"))
        );
        (is_name_error && !names.is_empty()).then(|| {
            names
                .into_iter()
                .take(3)
                .map(|name| {
                    let label = format!("Give {name} a value");
                    view! {
                        <button type="button" class="fx-offer" data-skin0="give-value"
                            on:click=move |_| {
                                let name = name.clone();
                                inputs.update(|rows| {
                                    rows.retain(|row| !(row.name.is_empty() && row.constant.is_empty()));
                                    rows.push(TestInput { name, constant: String::new() });
                                });
                                bench.tab.set(crate::Tab::Inputs);
                            }>{label}</button>
                    }
                })
                .collect_view()
        })
    };
    view! {
        <div class="fx-answer" data-skin0="answer">
            {body}
            <div class="fx-meta">
                <span class="fx-state" data-skin0="answer-state">{state_words}</span>
                {markers}
                {give_value}
            </div>
            <p class="fx-sr" role="status" data-skin0="announce">{announcement}</p>
        </div>
    }
}

fn value_view(bench: Bench, shown: Shown<TrialValue>, page: Callback<ArrayPosition>) -> AnyView {
    let provenance = match &shown.provenance {
        Provenance::Calculated { .. } => None,
        Provenance::Refused { reason, .. } => Some(format!("Refused: {reason}")),
        Provenance::Stale { .. } => Some("Out of date".to_owned()),
        Provenance::AsSaved => Some("Saved value, not calculated".to_owned()),
        Provenance::External { source, .. } => Some(format!("External: {source}")),
        Provenance::Literal => Some("Literal".to_owned()),
        Provenance::Empty => Some("Empty".to_owned()),
    };
    let note = provenance.map(|text| view! { <p class="fx-hint" data-skin0="provenance">{text}</p> });
    match shown.value {
        TrialValue::Scalar(cell) => {
            let raw = cell.raw.display();
            let kind = kind_of(&cell.raw);
            let error = match &cell.raw {
                RawValue::Error(code) => Some(error_meaning(code)),
                _ => None,
            };
            let same = raw == cell.formatted;
            let text = matches!(cell.raw, RawValue::Text(_));
            let shown_text = if text { visible_spaces(&cell.formatted) } else { cell.formatted.clone() };
            let matched = cell.conditional_match;
            let _ = bench;
            view! {
                <div class="fx-value-row" class:fx-error=error.is_some() class:fx-match=matched>
                    <output class="fx-value" data-skin0="formatted" for="formula">{shown_text}</output>
                    <span class="fx-type" data-skin0="answer-type">{kind}</span>
                    {error.map(|meaning| view! { <span class="fx-meaning" data-skin0="error-meaning">{meaning}</span> })}
                    {matched.then(|| view! { <span class="fx-rule-mark" data-skin0="rule-match">"Rule holds"</span> })}
                </div>
                <p class="fx-raw" class:fx-same=same aria-hidden=same.then_some("true")>
                    "Stored value: " <span data-skin0="raw">{raw}</span>
                </p>
                {note}
            }
            .into_any()
        }
        TrialValue::Array {
            rows,
            columns,
            position,
            cells,
        } => view! {
            <div class="fx-value-row">
                <output class="fx-value fx-value-array" for="formula">{format!("Array {rows} × {columns}")}</output>
                <span class="fx-type" data-skin0="answer-type">"Array"</span>
            </div>
            {note}
            <DataFrame rows columns position cells page/>
        }
        .into_any(),
    }
}

/// Text as a cell shows it, with leading and trailing spaces made visible.
fn visible_spaces(text: &str) -> String {
    let trimmed_start = text.len() - text.trim_start_matches(' ').len();
    let trimmed_end = text.len() - text.trim_end_matches(' ').len();
    if trimmed_start == 0 && trimmed_end == 0 {
        return text.to_owned();
    }
    let middle = text.trim_matches(' ');
    format!("{}{middle}{}", "·".repeat(trimmed_start), "·".repeat(trimmed_end))
}

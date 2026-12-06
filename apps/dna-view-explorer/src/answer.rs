//! The answer line under the formula (fxi1 picks 5, 6, 11): the value, its type and its state,
//! markers for settings that change it, and the words for each state (a syntax problem, `#NAME?`
//! and a workbook refusal are three different states).

use crate::tools::Port;
use crate::{Bench, SLOW_MS, refusal_reason};
use calc_formula_kernel::assist;
use calc_skin::clipboard::{self, Separator, grouped};
use calc_skin::{
    ArrayPosition, CalcGeneration, CalcMode, FormulaAnswer, FormulaQuery, Provenance, RawValue,
    Refusal, Shown, TestInput, TrialCell, TrialValue,
};
use dna_formula_ui::web::download_bytes;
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

/// Up to this a calculation's time is not shown: formulas are rarely slow, and the time is
/// clutter (owner, dc-rgudu). Apart from `SLOW_MS`, which pauses Auto.
const SHOW_TIME_ABOVE_MS: f64 = 100.0;

/// The state words under a settled answer: 'calculated', with the time only above 100 ms (as
/// shown, in whole milliseconds), marked slow above `SLOW_MS`.
fn settled_words(elapsed: Option<f64>) -> String {
    match elapsed {
        Some(ms) if ms > SLOW_MS => format!("calculated · {ms:.0} ms (slow)"),
        Some(ms) if ms.round() > SHOW_TIME_ABOVE_MS => format!("calculated · {ms:.0} ms"),
        _ => "calculated".to_owned(),
    }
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
    port: Port,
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
            return settled_words(elapsed.get());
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
                Some(shown) => value_view(bench, port, shown.clone(), page),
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

/// Where Copy and Download find every value of an answer (dc-zr6e1).
#[derive(Clone, Debug, PartialEq)]
enum Source {
    /// All of it is on screen: a single value, or an array whose page holds the whole array.
    Here { array: bool, rows: Vec<Vec<RawValue>> },
    /// The host holds the rest of the array the answer pinned.
    Host { calc: CalcGeneration },
    /// Part of an array that is no longer pinned (a saved or out-of-date value).
    Partial,
}

fn source_of(shown: &Shown<TrialValue>) -> Source {
    match &shown.value {
        TrialValue::Scalar(cell) => Source::Here { array: false, rows: vec![vec![cell.raw.clone()]] },
        TrialValue::Array { rows, columns, position, cells } => {
            let whole = *position == ArrayPosition::default()
                && cells.len() == *rows
                && cells.iter().all(|row| row.len() == *columns);
            match (&shown.provenance, whole) {
                (_, true) => Source::Here {
                    array: true,
                    rows: cells.iter().map(|row| row.iter().map(|cell| cell.raw.clone()).collect()).collect(),
                },
                (Provenance::Calculated { calc }, false) => Source::Host { calc: *calc },
                (_, false) => Source::Partial,
            }
        }
    }
}

/// Every value of the answer, from the screen or from the host; `Err` says why there is none.
fn with_values(port: Port, source: Source, done: impl FnOnce(Result<(bool, Vec<Vec<RawValue>>), String>) + 'static) {
    match source {
        Source::Here { array, rows } => done(Ok((array, rows))),
        Source::Partial => done(Err("Calculate again to copy the whole array.".into())),
        // The host refuses an array above the stated cell limit, saying how many cells it has.
        Source::Host { calc, .. } => port.with_value(|port| {
            port.ask(
                FormulaQuery::ArrayValues { calc },
                Box::new(move |answer| {
                    done(match answer {
                        Ok(FormulaAnswer::Values(rows)) => Ok((true, rows)),
                        Err(refusal) => Err(refusal_reason(&refusal)),
                        Ok(_) => Err("Unexpected formula reply".into()),
                    })
                }),
            )
        }),
    }
}

/// What Copy puts on the clipboard: a single value as one field, an array as tab-separated rows
/// that paste as cells into Excel and into DNA Calc's grid.
fn copy_text(array: bool, rows: &[Vec<RawValue>]) -> String {
    match (array, rows) {
        (false, [row]) if row.len() == 1 => clipboard::field(&clipboard::value_text(&row[0]), Separator::Tab),
        _ => clipboard::table(rows, Separator::Tab),
    }
}

fn size_words(rows: &[Vec<RawValue>]) -> String {
    let columns = rows.first().map_or(0, Vec::len);
    format!("{} × {}", grouped(rows.len()), grouped(columns))
}

/// Copies `text` with the browser's copy command, its `copy` event carrying the text: synchronous
/// inside the click, so it needs no clipboard permission. False when the browser refused it.
#[cfg(target_arch = "wasm32")]
fn copy_by_command(text: &str) -> bool {
    use leptos::wasm_bindgen::{JsCast, closure::Closure};
    use leptos::web_sys::{ClipboardEvent, EventTarget, HtmlDocument};
    let Some(document) = leptos::web_sys::window().and_then(|w| w.document()) else {
        return false;
    };
    let written = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = written.clone();
    let owned = text.to_owned();
    let listener = Closure::<dyn FnMut(ClipboardEvent)>::new(move |event: ClipboardEvent| {
        if let Some(data) = event.clipboard_data() {
            if data.set_data("text/plain", &owned).is_ok() {
                event.prevent_default();
                event.stop_immediate_propagation();
                seen.set(true);
            }
        }
    });
    let target: &EventTarget = document.as_ref();
    let callback = listener.as_ref().unchecked_ref();
    let _ = target.add_event_listener_with_callback_and_bool("copy", callback, true);
    let ran = document
        .dyn_ref::<HtmlDocument>()
        .and_then(|html| html.exec_command("copy").ok())
        .unwrap_or(false);
    let _ = target.remove_event_listener_with_callback_and_bool("copy", callback, true);
    ran && written.get()
}

/// Writes `text` to the clipboard and says whether the browser took it: the copy command first,
/// then the asynchronous Clipboard API (a reply from a worker can arrive after the click).
fn write_clipboard(text: &str, done: impl FnOnce(bool) + 'static) {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::{JsValue, closure::Closure};
        if copy_by_command(text) {
            return done(true);
        }
        let Some(window) = leptos::web_sys::window() else {
            return done(false);
        };
        let promise = window.navigator().clipboard().write_text(text);
        let once = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
        let rejected = once.clone();
        let ok = Closure::once(move |_: JsValue| {
            if let Some(done) = once.borrow_mut().take() {
                done(true);
            }
        });
        let fail = Closure::once(move |_: JsValue| {
            if let Some(done) = rejected.borrow_mut().take() {
                done(false);
            }
        });
        let _ = promise.then2(&ok, &fail);
        ok.forget();
        fail.forget();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = text;
        done(false);
    }
}

/// Copy beside every answer, and Download CSV and TSV beside an array (dc-zr6e1).
fn copy_actions(port: Port, source: Source, note: RwSignal<String>) -> impl IntoView {
    let array = !matches!(source, Source::Here { array: false, .. });
    let source = StoredValue::new(source);
    let copy = move |_| {
        with_values(port, source.get_value(), move |values| match values {
            Ok((array, rows)) => {
                let words = if array { format!("Copied the {} array.", size_words(&rows)) } else { "Copied.".to_owned() };
                write_clipboard(&copy_text(array, &rows), move |ok| {
                    let _ = note.try_set(if ok { words } else { "The browser did not allow Copy here.".to_owned() });
                });
            }
            Err(reason) => note.set(reason),
        });
    };
    let download = move |separator: Separator| {
        with_values(port, source.get_value(), move |values| match values {
            Ok((_, rows)) => {
                let columns = rows.first().map_or(0, Vec::len);
                let name = clipboard::file_name(rows.len(), columns, separator);
                let text = clipboard::file_text(&rows, separator);
                note.set(match download_bytes(&name, separator.media_type(), text.as_bytes()) {
                    Ok(()) => format!("Download started: {name}."),
                    Err(reason) => reason,
                });
            }
            Err(reason) => note.set(reason),
        });
    };
    view! {
        <span class="fx-copy" role="group" aria-label="Copy the answer">
            <button type="button" class="fx-link" data-skin0="copy" on:click=copy>"Copy"</button>
            {array.then(|| view! {
                <button type="button" class="fx-link" data-skin0="download-csv"
                    on:click=move |_| download(Separator::Comma)>"Download CSV"</button>
                <button type="button" class="fx-link" data-skin0="download-tsv" aria-label="Download TSV"
                    on:click=move |_| download(Separator::Tab)>"TSV"</button>
            })}
        </span>
    }
}

fn value_view(bench: Bench, port: Port, shown: Shown<TrialValue>, page: Callback<ArrayPosition>) -> AnyView {
    let note = RwSignal::new(String::new());
    let actions = copy_actions(port, source_of(&shown), note);
    let copy_note = view! { <p class="fx-note" aria-live="polite" data-skin0="copy-note">{move || note.get()}</p> };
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
            view! {
                <div class="fx-value-row" class:fx-error=error.is_some() class:fx-match=matched>
                    <output class="fx-value" data-skin0="formatted" for="formula">{shown_text}</output>
                    <span class="fx-type" data-skin0="answer-type">{kind}</span>
                    {error.map(|meaning| view! { <span class="fx-meaning" data-skin0="error-meaning">{meaning}</span> })}
                    {matched.then(|| view! { <span class="fx-rule-mark" data-skin0="rule-match">"Rule holds"</span> })}
                    {actions}
                </div>
                <p class="fx-raw" class:fx-same=same aria-hidden=same.then_some("true")>
                    "Stored value: " <span data-skin0="raw">{raw}</span>
                </p>
                {copy_note}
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
                <output class="fx-value fx-value-array" data-skin0="array-size" for="formula">
                    {format!("Array {} × {}", grouped(rows), grouped(columns))}
                </output>
                <span class="fx-type" data-skin0="answer-type">"Array"</span>
                {actions}
            </div>
            {copy_note}
            {note}
            <DataFrame rows columns position cells page headers=bench.headers/>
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

#[cfg(test)]
mod copy_tests {
    use super::*;

    fn cell(raw: RawValue) -> TrialCell {
        TrialCell { formatted: raw.display(), raw, conditional_match: false }
    }

    fn number(value: f64) -> RawValue {
        RawValue::Number { bits: value.to_bits() }
    }

    fn calculated(value: TrialValue) -> Shown<TrialValue> {
        Shown { value, provenance: Provenance::Calculated { calc: CalcGeneration(7) } }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn copy_takes_what_is_on_screen_only_when_it_is_the_whole_answer() {
        let scalar = calculated(TrialValue::Scalar(cell(number(0.1 + 0.2))));
        let Source::Here { array: false, rows } = source_of(&scalar) else { panic!("a value is here") };
        assert_eq!(copy_text(false, &rows), "0.30000000000000004");

        let small = calculated(TrialValue::Array {
            rows: 2,
            columns: 2,
            position: ArrayPosition::default(),
            cells: vec![
                vec![cell(number(1.0)), cell(RawValue::Text("a\tb".encode_utf16().collect()))],
                vec![cell(RawValue::Logical(true)), cell(RawValue::Error("#N/A".into()))],
            ],
        });
        let Source::Here { array: true, rows } = source_of(&small) else { panic!("the whole array is here") };
        assert_eq!(copy_text(true, &rows), "1\t\"a\tb\"\r\nTRUE\t#N/A\r\n");
        assert_eq!(size_words(&rows), "2 × 2");

        let page = vec![vec![cell(number(1.0)); 16]; 32];
        let large = calculated(TrialValue::Array { rows: 1000, columns: 20, position: ArrayPosition::default(), cells: page.clone() });
        assert_eq!(source_of(&large), Source::Host { calc: CalcGeneration(7) });
        let saved = Shown { provenance: Provenance::AsSaved, ..large };
        assert_eq!(source_of(&saved), Source::Partial);
        // The last page of an array is not the whole array either.
        let last = calculated(TrialValue::Array {
            rows: 33,
            columns: 1,
            position: ArrayPosition { row: 32, column: 0 },
            cells: vec![vec![cell(number(33.0))]],
        });
        assert_eq!(source_of(&last), Source::Host { calc: CalcGeneration(7) });
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_single_text_value_is_quoted_only_when_excel_would_quote_it() {
        let text = |s: &str| vec![vec![RawValue::Text(s.encode_utf16().collect())]];
        assert_eq!(copy_text(false, &text("plain words")), "plain words");
        assert_eq!(copy_text(false, &text("two\nlines")), "\"two\nlines\"");
        assert_eq!(copy_text(false, &text("say \"hi\"")), "\"say \"\"hi\"\"\"");
        assert_eq!(copy_text(false, &[vec![RawValue::Logical(false)]]), "FALSE");
        assert_eq!(copy_text(false, &[vec![RawValue::Error("#DIV/0!".into())]]), "#DIV/0!");
    }
}

#[cfg(test)]
mod state_tests {
    use super::*;

    /// dc-rgudu (owner 2026-12-06): the time under the answer is clutter for a fast formula; it
    /// shows only above 100 ms, and above SLOW_MS (150, Auto's pause) it is marked slow.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_rgudu_the_time_shows_only_above_100_ms() {
        assert_eq!(settled_words(None), "calculated");
        assert_eq!(settled_words(Some(0.4)), "calculated");
        assert_eq!(settled_words(Some(29.0)), "calculated");
        assert_eq!(settled_words(Some(100.0)), "calculated");
        assert_eq!(settled_words(Some(100.4)), "calculated", "shown as 100 ms, so not above 100");
        assert_eq!(settled_words(Some(101.0)), "calculated · 101 ms");
        assert_eq!(settled_words(Some(150.0)), "calculated · 150 ms");
        assert_eq!(settled_words(Some(412.0)), "calculated · 412 ms (slow)");
    }
}

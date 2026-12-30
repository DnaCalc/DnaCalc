//! What a formula would give, shown while it is typed. Nothing is entered: the workbook works it out as it does for F9.

use super::author::Entry;
use super::{Key, Live, State, query};
use leptos::prelude::*;
use std::time::Duration;

/// A pause this long in the typing, and the workbook is asked.
const PAUSE: Duration = Duration::from_millis(180);
/// How many values of an array are named.
const SHOWN: usize = 8;

/// The size of a calculated result: rows and columns, `None` for one value.
pub(super) fn shape(shown: &str) -> Option<(u32, u32)> {
    let (rows, columns) = shown.strip_prefix("array of ")?.strip_suffix(" columns")?.split_once(" rows by ")?;
    Some((rows.parse().ok()?, columns.parse().ok()?))
}

/// The result in a line: a value as it is, and an array by its size and first values.
fn told(value: &calc_skin::parts::PartValue) -> String {
    let Some((rows, columns)) = shape(&value.shown) else {
        let (kind, rest) = value.shown.split_once(' ').unwrap_or((&value.shown, ""));
        return match kind {
            "number" => rest.parse::<f64>().map_or_else(|_| rest.to_owned(), short),
            "text" => rest.strip_prefix('"').and_then(|text| text.strip_suffix('"')).unwrap_or(rest).replace("\"\"", "\""),
            "logical" | "error" => rest.to_owned(),
            _ => value.shown.clone(),
        };
    };
    let count = |number: u32, one: &str| format!("{number} {one}{}", if number == 1 { "" } else { "s" });
    let size = format!("{} × {}", count(rows, "row"), count(columns, "column"));
    let first = values(&value.literal, SHOWN);
    let more = u64::from(rows) * u64::from(columns) > first.len() as u64;
    format!("{size}: {}{}", first.join(", "), if more { ", …" } else { "" })
}

/// Fifteen digits are what a worksheet shows at most.
fn short(number: f64) -> String {
    let rounded: f64 = format!("{number:.14e}").parse().unwrap_or(number);
    format!("{rounded}")
}

/// The first values of an array constant, across its first row and on.
fn values(literal: &str, most: usize) -> Vec<String> {
    let mut values = vec![String::new()];
    let mut quoted = false;
    for c in literal.trim_start_matches('{').trim_end_matches('}').chars() {
        match c {
            '"' => quoted = !quoted,
            ',' | ';' if !quoted => {
                if values.len() == most {
                    break;
                }
                values.push(String::new());
                continue;
            }
            _ => {}
        }
        values.last_mut().expect("there is always one").push(c);
    }
    values.iter().map(|value| value.parse::<f64>().map_or_else(|_| value.clone(), short)).collect()
}

/// The line under an open editor. It keeps its place while there is nothing to say, so nothing below it moves.
pub(super) fn line(state: State, text: Signal<String>, at: Signal<Option<Key>>) -> impl IntoView {
    let asked = RwSignal::new(None::<query::EvaluateDraftPart>);
    let turn = StoredValue::new_local(0_u64);
    Effect::new(move |_| {
        let (text, at) = (text.get(), at.get());
        let mine = turn.try_update_value(|turn| { *turn += 1; *turn }).unwrap_or_default();
        let question = Entry::read(&text).ok().and_then(|entry| formula(&entry.text, at?));
        set_timeout(move || {
            if turn.try_get_value() == Some(mine) {
                asked.try_set(question);
            }
        }, PAUSE);
    });
    let answer = state.session.following_with_budget::<query::EvaluateDraftPart>(dna_kit::live_tree::EXPRESSION_BUDGET);
    let shown = Memo::new(move |before: Option<&Option<String>>| match (answer.at(asked.get()), asked.with(Option::is_some)) {
        (_, false) => None,
        (Live::Ready(answer), _) => Some(told(&answer.body)),
        // A formula that is half typed has no result, and that needs no words.
        (Live::Refused(_), _) => None,
        _ => before.cloned().flatten(),
    });
    view! {
        <p class="dna-notebook-preview" role="status" data-notebook-preview=move || shown.get().is_some().to_string()>
            <span>{move || shown.get().map(|shown| format!("= {shown}"))}</span>
        </p>
    }
}

/// The question for the whole of a formula, `None` for a value.
pub(super) fn formula(text: &str, at: Key) -> Option<query::EvaluateDraftPart> {
    let len = text.strip_prefix('=').map(|text| text.encode_utf16().count()).filter(|len| *len > 0)?;
    Some(query::EvaluateDraftPart { at, formula: text.into(), start: 1, len, calls: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_result_is_told_in_a_line() {
        let value = |literal: &str, shown: &str| told(&calc_skin::parts::PartValue { literal: literal.into(), shown: shown.into() });
        for (literal, shown, text) in [
            ("3400", "number 3400", "3400"),
            ("0.30000000000000004", "number 0.30000000000000004", "0.3"),
            ("\"a \"\"b\"\"\"", "text \"a \"\"b\"\"\"", "a \"b\""),
            ("#N/A", "error #N/A", "#N/A"),
            ("{1;2;3}", "array of 3 rows by 1 columns", "3 rows × 1 column: 1, 2, 3"),
            ("{\"a,b\",2}", "array of 1 rows by 2 columns", "1 row × 2 columns: \"a,b\", 2"),
            ("{1;2;3;4;5;6;7;8;9;10}", "array of 10 rows by 1 columns", "10 rows × 1 column: 1, 2, 3, 4, 5, 6, 7, 8, …"),
        ] {
            assert_eq!(value(literal, shown), text);
        }
        assert_eq!(shape("array of 3 rows by 2 columns"), Some((3, 2)));
        assert_eq!(shape("number 3"), None);
    }
}

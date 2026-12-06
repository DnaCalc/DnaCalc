//! The daily puzzles (`docs/fun/daily-puzzles.json`) as the Explorer's puzzle bar reads them
//! (fxi1 pick 13): the question, Excel's recorded answer and the choices in the order the
//! daily page and mail show them, so a link's `g=<n>` names the same choice.

use serde_json::Value;

// include_bytes!, not include_str!: the portable-package scan allows only the former.
const DATA: &[u8] = include_bytes!("../../../docs/fun/daily-puzzles.json");

#[derive(Clone, Debug, PartialEq)]
pub struct Puzzle {
    pub id: String,
    pub tier: String,
    pub topic: String,
    pub formula: String,
    pub question: String,
    /// Excel's recorded answer, as the puzzle shows it.
    pub answer: String,
    pub explanation: String,
    /// The choices in the page's order: `g` indexes this.
    pub choices: Vec<String>,
    /// Formulas to try next; calculated here, never claimed as Excel's.
    pub follow_ups: Vec<String>,
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

/// The puzzle with this id.
pub fn puzzle(id: &str) -> Option<Puzzle> {
    let data: Value = serde_json::from_slice(DATA).ok()?;
    let entry = data["puzzles"].as_array()?.iter().find(|p| p["id"] == id)?;
    let answer = text(entry, "answer");
    let mut choices = vec![answer.clone()];
    choices.extend(
        entry["wrong"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned),
    );
    shuffle(id, &mut choices);
    Some(Puzzle {
        id: id.to_owned(),
        tier: text(entry, "tier"),
        topic: text(entry, "topic"),
        formula: text(entry, "formula"),
        question: text(entry, "question"),
        answer,
        explanation: text(entry, "explanation"),
        choices,
        follow_ups: entry["follow_ups"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
    })
}

/// `docs/site/daily.js`'s order, exactly: FNV-1a of the id (UTF-16 units) seeds mulberry32, and a
/// Fisher-Yates pass over `[answer, ...wrong]`.
fn shuffle(id: &str, items: &mut [String]) {
    let mut hash: u32 = 0x811c_9dc5;
    for unit in id.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let mut state = hash;
    let mut next = move || {
        state = state.wrapping_add(0x6D2B_79F5);
        let mut t = state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    };
    for i in (1..items.len()).rev() {
        let j = (next() * (i as f64 + 1.0)).floor() as usize;
        items.swap(i, j);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The order daily.js and daily-mail.py give (read from `tools/site/daily-mail.py`'s own
    /// `order`, run over these puzzles).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn choices_follow_the_daily_pages_order() {
        let first = puzzle("newcomer-01").unwrap();
        assert_eq!(first.formula, "=1+TRUE");
        assert_eq!(first.answer, "2");
        assert_eq!(first.choices, ORDER_NEWCOMER_01.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(puzzle("no-such-puzzle"), None);
    }

    const ORDER_NEWCOMER_01: &[&str] = &["1", "2", "TRUE", "#VALUE!"];
    const ORDER_NEWCOMER_03: &[&str] = &["0", "#VALUE!", "TRUE", "FALSE"];

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_second_puzzle_orders_the_same_way() {
        let third = puzzle("newcomer-03").unwrap();
        assert_eq!(third.choices, ORDER_NEWCOMER_03.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    }
}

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

/// The puzzle docs/site/daily.js shows on `day` (whole days since 1970-01-01, UTC): its
/// `puzzleForDay`, which tools/site/daily-mail.py repeats.
pub fn id_of_day(day: i64) -> Option<String> {
    let data: Value = serde_json::from_slice(DATA).ok()?;
    let ids: Vec<&str> = data["puzzles"]
        .as_array()?
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    let count = i64::try_from(ids.len()).ok().filter(|n| *n > 0)?;
    let order = cycle_order(&ids, day.div_euclid(count));
    let at = usize::try_from(day.rem_euclid(count)).ok()?;
    Some(ids[order[at]].to_owned())
}

/// One cycle of `ids.len()` days (daily.js `cycleOrder`): positions sorted by FNV-1a of
/// "<id>/<cycle>", ties by position; a cycle never starts with the puzzle that ended the one before.
fn cycle_order(ids: &[&str], cycle: i64) -> Vec<usize> {
    let raw = |cycle: i64| {
        let mut order: Vec<usize> = (0..ids.len()).collect();
        order.sort_by_key(|&i| (fnv1a(&format!("{}/{cycle}", ids[i])), i));
        order
    };
    let mut order = raw(cycle);
    if order.len() > 2 && raw(cycle - 1).last() == order.first() {
        order.swap(0, 1);
    }
    order
}

/// FNV-1a over UTF-16 units, as daily.js's `seed`.
fn fnv1a(text: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for unit in text.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// A tier as the puzzle bar and the daily page name it: `newcomer` is "Newcomer level".
pub fn level_words(tier: &str) -> String {
    format!("{} level", capitalized(tier))
}

/// A topic as the puzzle bar, the daily page and the daily mail name it: capitalised.
pub fn topic_words(topic: &str) -> String {
    capitalized(topic)
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

impl Puzzle {
    /// The bar's first line, as docs/site/daily.js writes the daily page's: "Puzzle of the day ·
    /// Newcomer level · Coercion", or "Puzzle · ..." for another day's puzzle.
    pub fn heading(&self, today: bool) -> String {
        format!(
            "{} · {} · {}",
            if today { "Puzzle of the day" } else { "Puzzle" },
            level_words(&self.tier),
            topic_words(&self.topic)
        )
    }
}

/// `docs/site/daily.js`'s order, exactly: FNV-1a of the id (UTF-16 units) seeds mulberry32, and a
/// Fisher-Yates pass over `[answer, ...wrong]`.
fn shuffle(id: &str, items: &mut [String]) {
    let mut state = fnv1a(id);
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

    /// dc-vmsqt: the bar names the level in words, as docs/site/daily.js does.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_vmsqt_the_heading_names_the_level_and_topic() {
        let first = puzzle("newcomer-01").unwrap();
        assert_eq!(first.heading(true), "Puzzle of the day · Newcomer level · Coercion");
        assert_eq!(first.heading(false), "Puzzle · Newcomer level · Coercion");
        assert_eq!(level_words("practitioner"), "Practitioner level");
        assert_eq!(level_words("expert"), "Expert level");
        // As the daily mail capitalises them (tools/site/daily-mail.py).
        assert_eq!(topic_words("text"), "Text");
        assert_eq!(topic_words("let-lambda"), "Let-lambda");
    }

    /// dc-vmsqt: the puzzle of the day is the one daily.js shows that day. The ids are
    /// tools/site/daily-mail.py's own `puzzle_for` (daily.js's twin) run over these puzzles.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_vmsqt_the_puzzle_of_the_day_follows_the_daily_page() {
        for (day, id) in [
            (0, "newcomer-22"),
            (89, "newcomer-29"),
            (90, "newcomer-22"),
            (180, "practitioner-18"),
            (-1, "practitioner-05"),
            (20_794, "newcomer-11"), // 2026-12-07
        ] {
            assert_eq!(id_of_day(day).as_deref(), Some(id), "day {day}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_second_puzzle_orders_the_same_way() {
        let third = puzzle("newcomer-03").unwrap();
        assert_eq!(third.choices, ORDER_NEWCOMER_03.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    }
}

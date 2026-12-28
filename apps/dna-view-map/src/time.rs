//! Time in a model, as formulas of the workbook. The clock is one `RTD` cell with the cells that control it. A
//! memory keeps the value of the tick before in two registers that take turns, so everything a tick calculates reads
//! the same standing values, in any order, and calculating again in the same tick changes nothing:
//!
//! - now: `=IF(tick=0,start,IF(ISODD(tick),even,odd))`
//! - odd: `=IF(ISODD(tick),next,odd)`, even: `=IF(ISODD(tick),even,next)`
//!
//! The registers read themselves, so Excel's iterative calculation has to be on. The view knows a clock or a memory
//! by these formulas only: nothing about them is kept outside the workbook.

use super::*;
use calc_skin::{Change, IterationChoice, ModelChange};
use dna_kit::named_line::definition;

/// The name of the worksheet that a new clock gets, with the memories below it.
pub(super) const SHEET: &str = "Time";
/// The row of the memories' headings on that worksheet.
const HEADINGS: u32 = 10;
/// The first row for a memory.
pub(super) const FIRST_MEMORY: u32 = HEADINGS + 1;

/// The cells of a clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Clock {
    pub tick: Key,
    pub rate: Option<Key>,
    pub running: Option<Key>,
    /// The cell that stops the clock while it is TRUE.
    pub stop: Option<Key>,
    pub by_hand: Option<Key>,
    pub resets: Option<Key>,
    /// The size of a tick, and the time: the ticks times that size.
    pub step: Option<Key>,
    pub time: Option<Key>,
}

impl Clock {
    pub fn cells(&self) -> impl Iterator<Item = Key> {
        [Some(self.tick), self.rate, self.running, self.stop, self.by_hand, self.resets, self.step, self.time].into_iter().flatten()
    }
}

/// The cells of a memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Memory {
    pub now: Key,
    pub start: Option<Key>,
    pub next: Key,
    pub odd: Key,
    pub even: Key,
}

/// The arguments of a formula that is one call of this function.
pub(super) fn call<'a>(formula: &'a str, name: &str) -> Option<Vec<&'a str>> {
    let text = formula.trim();
    let text = text.strip_prefix('=').unwrap_or(text).trim();
    let open = text.find('(')?;
    let inside = text[open + 1..].strip_suffix(')')?;
    if !text[..open].trim().eq_ignore_ascii_case(name) {
        return None;
    }
    let (mut arguments, mut start, mut depth, mut quote) = (Vec::new(), 0, 0_i32, None);
    for (at, c) in inside.char_indices() {
        match (quote, c) {
            (Some(held), c) if c == held => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '{' | '[') => depth += 1,
            (None, ')' | '}' | ']') => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            (None, ',') if depth == 0 => {
                arguments.push(inside[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    arguments.push(inside[start..].trim());
    (depth == 0 && quote.is_none()).then_some(arguments)
}

/// What a formula's words stand for: the cell of a name or an address on this worksheet or another.
pub(super) struct Words<'a> {
    pub names: &'a dyn Fn(&str) -> Option<Key>,
    pub sheet: &'a dyn Fn(&str) -> Option<Sheet>,
}

impl Words<'_> {
    pub fn cell(&self, text: &str, on: Sheet) -> Option<Key> {
        let text = text.trim();
        let (sheet, cell) = match text.rsplit_once('!') {
            Some((name, cell)) => {
                let name = name.strip_prefix('\'').and_then(|name| name.strip_suffix('\'')).map_or_else(|| name.to_owned(), |name| name.replace("''", "'"));
                ((self.sheet)(&name)?, cell)
            }
            None => (on, text),
        };
        address(cell, sheet).or_else(|| (self.names)(text))
    }
}

fn address(text: &str, sheet: Sheet) -> Option<Key> {
    let text = text.replace('$', "");
    let letters = text.chars().take_while(char::is_ascii_alphabetic).count();
    let row: u32 = text[letters..].parse().ok()?;
    if !(1..=3).contains(&letters) || row == 0 || row > 1_048_576 || text[letters..].starts_with(['+', '-']) {
        return None;
    }
    let column = text[..letters].bytes().fold(0, |sum, c| sum * 26 + u32::from(c.to_ascii_uppercase() - b'A') + 1);
    (column <= 16_384).then_some(Key(sheet.0, sheet.1, row, column))
}

/// The clock that this formula is. Its size of a tick and its time are found by [`clock_time`].
pub(super) fn clock(at: Key, formula: &str, words: &Words<'_>) -> Option<Clock> {
    let arguments = call(formula, "RTD")?;
    let [server, machine, _, kind, controls @ ..] = arguments.as_slice() else { return None };
    if !server.eq_ignore_ascii_case("\"DnaCalc.Clock\"") || !(machine.is_empty() || *machine == "\"\"") || !kind.eq_ignore_ascii_case("\"tick\"") {
        return None;
    }
    let on = Sheet(at.0, at.1);
    let cell = |index: usize| controls.get(index).and_then(|text| words.cell(text, on));
    let mut found = Clock {
        tick: at, rate: cell(0), running: cell(1), stop: None, by_hand: cell(2), resets: cell(3), step: None, time: None,
    };
    if let Some(both) = controls.get(1).and_then(|text| call(text, "AND"))
        && let [running, stop] = both.as_slice()
        && let Some([stop]) = call(stop, "NOT").as_deref()
    {
        (found.running, found.stop) = (words.cell(running, on), words.cell(stop, on));
    }
    Some(found)
}

/// The size of a tick, when this formula is the time of the clock: the tick times one cell.
pub(super) fn clock_time(at: Key, formula: &str, clock: &Clock, words: &Words<'_>) -> Option<Key> {
    let (left, right) = formula.trim().strip_prefix('=')?.split_once('*')?;
    let on = Sheet(at.0, at.1);
    (words.cell(left, on)? == clock.tick).then(|| words.cell(right, on)).flatten()
}

/// The memory whose value this formula shows. `formula_at` gives the formula of another cell.
pub(super) fn memory(at: Key, formula: &str, clock: Key, words: &Words<'_>, formula_at: &dyn Fn(Key) -> Option<String>) -> Option<Memory> {
    let on = |at: Key| Sheet(at.0, at.1);
    let tick = |text: &str, at: Key| words.cell(text, on(at)) == Some(clock);
    let odd_tick = |text: &str, at: Key| matches!(call(text, "ISODD").as_deref(), Some([inner]) if tick(inner, at));
    let outer = call(formula, "IF")?;
    let [first, start, rest] = outer.as_slice() else { return None };
    let (left, zero) = first.split_once('=')?;
    if !tick(left, at) || zero.trim() != "0" {
        return None;
    }
    let turn = call(rest, "IF")?;
    let [when, even, odd] = turn.as_slice() else { return None };
    let (even, odd) = (words.cell(even, on(at))?, words.cell(odd, on(at))?);
    if !odd_tick(when, at) {
        return None;
    }
    let register = |held: Key, while_odd: bool| {
        let formula = formula_at(held)?;
        let parts = call(&formula, "IF")?;
        let [when, first, second] = parts.as_slice() else { return None };
        let (next, own) = if while_odd { (first, second) } else { (second, first) };
        (odd_tick(when, held) && words.cell(own, on(held)) == Some(held)).then(|| words.cell(next, on(held))).flatten()
    };
    let next = register(odd, true)?;
    (register(even, false)? == next).then_some(Memory { now: at, start: words.cell(start, on(at)), next, odd, even })
}

fn enter(at: Key, text: impl Into<String>) -> Change {
    Change::Model(ModelChange::Enter { at, text: text.into(), over: false })
}

/// Text that stays text, whatever it looks like.
fn label(at: Key, text: &str) -> Change {
    enter(at, format!("'{text}"))
}

pub(super) fn cell(sheet: Sheet, row: u32, column: u32) -> Key {
    Key(sheet.0, sheet.1, row, column)
}

/// Excel's settings as the registers need them. A workbook that calculates its circles already keeps its own number
/// of passes. A change of any size has to count, or a slow model would stand still.
pub(super) fn iteration(now: Option<IterationChoice>) -> Option<IterationChoice> {
    const ANY: f64 = 1e-300;
    let now = now.unwrap_or(IterationChoice { enabled: false, max_iterations: 100, max_change_bits: 0.001_f64.to_bits() });
    let next = IterationChoice {
        enabled: true,
        max_iterations: if now.enabled { now.max_iterations } else { now.max_iterations.max(100) },
        max_change_bits: ANY.to_bits(),
    };
    (next != now).then_some(next)
}

/// The name by which the clock knows the model. One Excel has one clock for all its workbooks, so each model has a name
/// of its own.
fn model_name() -> String {
    #[cfg(target_arch = "wasm32")]
    let made = dna_kit::format_utc_millis(leptos::web_sys::js_sys::Date::now() as u64);
    #[cfg(not(target_arch = "wasm32"))]
    let made = None::<String>;
    made.map_or_else(|| "Model".into(), |made| format!("Model {}", made.trim_end_matches('Z').replace('T', " ")))
}

/// Puts a clock on this worksheet, with its cells labelled and named.
pub(super) fn clock_changes(sheet: Sheet, name: &str, now: Option<IterationChoice>) -> Vec<Change> {
    let tick = format!("=RTD(\"DnaCalc.Clock\",,\"{}\",\"tick\",B4,AND(B5,NOT(B6)),B7,B8)", model_name());
    let rows: [(&str, &str, &str, &str); 8] = [
        ("Time", "Time", "=B2*B3", "The time now: ticks times the size of a tick"),
        ("Tick", "Time.Tick", &tick, "DNA Calc's clock counts up while it runs. Excel needs the DNA Calc clock add-in for it"),
        ("Size of a tick", "Time.Step", "1", "How much time one tick stands for"),
        ("Ticks per second", "Time.Rate", "5", "How fast it runs"),
        ("Running", "Time.Running", "FALSE", ""),
        ("Stop when", "Time.Stop", "FALSE", "A formula that is TRUE when the clock has to stop"),
        ("Steps by hand", "Time.ByHand", "0", "One more is one more tick"),
        ("Starts again", "Time.Resets", "0", "One more is back to tick 0"),
    ];
    let mut changes: Vec<_> = iteration(now).map(|choice| Change::Model(ModelChange::Iteration(choice))).into_iter().collect();
    for (row, (text, defined, _, note)) in (1..).zip(rows) {
        changes.push(label(cell(sheet, row, 1), text));
        changes.push(definition(defined, name, cell(sheet, row, 2)));
        if !note.is_empty() {
            changes.push(label(cell(sheet, row, 3), note));
        }
    }
    changes.extend((1..).zip(rows).map(|(row, (_, _, entry, _))| enter(cell(sheet, row, 2), entry)));
    for (column, text) in (1..).zip(["Memory", "Starts at", "Next", "Kept on odd ticks", "Kept on even ticks"]) {
        changes.push(label(cell(sheet, HEADINGS, column), text));
    }
    changes
}

/// A memory to write: the cell that shows it, its name, what it starts at and what it becomes with each tick.
pub(super) struct Writing<'a> {
    pub now: Key,
    pub name: &'a str,
    pub start: &'a str,
    pub next: &'a str,
}

/// Writes a memory in one row of the clock's worksheet.
pub(super) fn memory_changes(sheet: Sheet, sheet_name: &str, row: u32, tick: &str, writing: &Writing<'_>) -> Vec<Change> {
    let Writing { now, name, start, next } = *writing;
    let mut changes = vec![label(cell(sheet, row, 1), name)];
    let part = |part: &str| format!("{name}.{part}");
    for (column, held) in (2..).zip(["Start", "Next", "Odd", "Even"]) {
        changes.push(definition(&part(held), sheet_name, cell(sheet, row, column)));
    }
    changes.extend([
        enter(cell(sheet, row, 2), start),
        enter(cell(sheet, row, 3), next),
        enter(cell(sheet, row, 4), format!("=IF(ISODD({tick}),{name}.Next,{name}.Odd)")),
        enter(cell(sheet, row, 5), format!("=IF(ISODD({tick}),{name}.Even,{name}.Next)")),
        enter(now, format!("=IF({tick}=0,{name}.Start,IF(ISODD({tick}),{name}.Even,{name}.Odd))")),
    ]);
    changes
}

/// Takes the parts of a memory out of the workbook. The cell that shows it becomes what it would have been next.
pub(super) fn forget_changes(memory: &Memory, next: &str, names: Vec<String>) -> Vec<Change> {
    let mut areas: Vec<_> = [memory.start, Some(memory.next), Some(memory.odd), Some(memory.even)].into_iter().flatten().map(|at| Area(at, at)).collect();
    // The name in the first column of the clock's worksheet.
    if memory.next.3 == 3 && memory.odd == Key(memory.next.0, memory.next.1, memory.next.2, 4) {
        let named = Key(memory.next.0, memory.next.1, memory.next.2, 1);
        areas.push(Area(named, named));
    }
    let mut changes: Vec<_> = names.into_iter().map(|name| Change::Model(ModelChange::Name {
        scope: calc_skin::NameScope::Workbook,
        change: calc_skin::NameChange::Remove { name },
    })).collect();
    changes.push(Change::Model(ModelChange::ClearContents { areas }));
    changes.push(enter(memory.now, next));
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Sheet = Sheet(0, 0);

    fn names(name: &str) -> Option<Key> {
        let row = match name.to_ascii_lowercase().as_str() {
            "time.tick" => 2,
            "level" => 20,
            "level.start" => 21,
            "level.next" => 22,
            "level.odd" => 23,
            "level.even" => 24,
            _ => return None,
        };
        Some(cell(ON, row, 2))
    }

    fn words<'a>() -> Words<'a> {
        Words { names: &names, sheet: &|name| (name == "My Time").then_some(Sheet(3, 0)) }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_call_is_split_where_its_own_commas_are() {
        assert_eq!(call("=IF(A1, SUM(B1,C1) ,\"a,b\")", "if"), Some(vec!["A1", "SUM(B1,C1)", "\"a,b\""]));
        assert_eq!(call("=IF(A1,1,2)+IF(B1,1,2)", "IF"), None);
        assert_eq!(call("=SUM(1)", "IF"), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_clock_is_known_by_its_formula_with_names_or_addresses() {
        let at = cell(ON, 2, 2);
        let own = clock(at, "=RTD(\"DnaCalc.Clock\",,\"Model\",\"tick\",B4,AND(B5,NOT(B6)),B7,B8)", &words()).unwrap();
        assert_eq!((own.rate, own.running, own.stop), (Some(cell(ON, 4, 2)), Some(cell(ON, 5, 2)), Some(cell(ON, 6, 2))));
        assert_eq!((own.by_hand, own.resets), (Some(cell(ON, 7, 2)), Some(cell(ON, 8, 2))));
        let plain = clock(at, "=RTD(\"dnacalc.clock\",,\"Stock\",\"tick\",'My Time'!$B$4,B5)", &words()).unwrap();
        assert_eq!((plain.rate, plain.running, plain.stop, plain.by_hand), (Some(cell(Sheet(3, 0), 4, 2)), Some(cell(ON, 5, 2)), None, None));
        assert_eq!(clock(at, "=RTD(\"Prices\",,\"A\",\"tick\")", &words()), None);
        assert_eq!(clock_time(cell(ON, 1, 2), "=B2*B3", &own, &words()), Some(cell(ON, 3, 2)));
        assert_eq!(clock_time(cell(ON, 1, 2), "=B4*B3", &own, &words()), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_memory_written_here_is_read_back_and_a_changed_one_is_not() {
        let writing = Writing { now: cell(ON, 20, 2), name: "Level", start: "100", next: "=Level+1" };
        let changes = memory_changes(ON, "Time", 11, "Time.Tick", &writing);
        let entered: Vec<_> = changes.iter().filter_map(|change| match change {
            Change::Model(ModelChange::Enter { at, text, .. }) => Some((*at, text.clone())),
            _ => None,
        }).collect();
        let formula = |at: Key| {
            // The names of this test stand for a column of cells, the written row for the same parts.
            let place = [21, 22, 23, 24].iter().position(|row| *row == at.2).map_or(at, |part| cell(ON, 11, part as u32 + 2));
            entered.iter().find(|(held, _)| *held == place).map(|(_, text)| text.clone())
        };
        let now = formula(cell(ON, 20, 2)).unwrap();
        let part = |row| cell(ON, row, 2);
        assert_eq!(
            memory(part(20), &now, part(2), &words(), &formula),
            Some(Memory { now: part(20), start: Some(part(21)), next: part(22), odd: part(23), even: part(24) }),
        );
        assert_eq!(memory(part(20), &now, part(3), &words(), &formula), None, "another cell's ticks");
        let turned = |at: Key| formula(if at == part(23) { part(24) } else { at });
        assert_eq!(memory(part(20), &now, part(2), &words(), &turned), None, "both registers for the same ticks");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_workbook_that_iterates_keeps_its_number_of_passes() {
        let ready = iteration(None).unwrap();
        assert_eq!((ready.enabled, ready.max_iterations), (true, 100));
        assert_eq!(iteration(Some(ready)), None);
        let own = IterationChoice { enabled: true, max_iterations: 7, ..ready };
        assert_eq!(iteration(Some(own)), None);
    }
}

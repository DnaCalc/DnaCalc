//! Formulas that say the same from their own cells, as the copies down a column do, told apart without reading each.

use super::{
    CellKey, FormulaAnchor, FormulaTemplate, MAX_COLUMNS, MAX_ROWS, ReferenceNotation, column_letters, formula_template, is_cell_callee,
};
use std::collections::HashMap;
use std::fmt::Write;

/// A reference to one cell in a formula's text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Cell {
    /// Whether a `$` keeps the row, and then the row, else its distance from the formula's cell.
    row: (bool, i64),
    column: (bool, i64),
}

/// A formula's text with its cells apart from the rest: the text before each cell, the cell, and the text at the end.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Parts<'a> {
    cells: Vec<(&'a str, Cell)>,
    end: &'a str,
}

/// The cell that `word` names, in capitals and within the sheet; `None` for any other word.
fn cell(word: &[u8], from: CellKey) -> Option<Cell> {
    let mut rest = word;
    let mut dollar = || {
        let has = rest.first() == Some(&b'$');
        rest = &rest[usize::from(has)..];
        has
    };
    let column_kept = dollar();
    let letters = rest.iter().take_while(|sign| sign.is_ascii_uppercase()).count();
    let column = rest[..letters].iter().take(4).fold(0, |number, sign| number * 26 + u32::from(sign - b'A') + 1);
    rest = &rest[letters..];
    let mut dollar = || {
        let has = rest.first() == Some(&b'$');
        rest = &rest[usize::from(has)..];
        has
    };
    let row_kept = dollar();
    let whole = (1..=7).contains(&rest.len()) && rest[0] != b'0' && rest.iter().all(u8::is_ascii_digit);
    if !(1..=3).contains(&letters) || column > MAX_COLUMNS || !whole {
        return None;
    }
    let row = rest.iter().fold(0, |number, sign| number * 10 + u32::from(sign - b'0'));
    let axis = |kept, at: u32, from: u32| (kept, i64::from(at) - if kept { 0 } else { i64::from(from) });
    (row <= MAX_ROWS).then(|| Cell { row: axis(row_kept, row, from.row()), column: axis(column_kept, column, from.column()) })
}

/// The parts of `text`, or `None` where this short reading can't tell: a table or another workbook in brackets, a cell
/// that is called, signs beyond ASCII, trimmed ranges, and whole rows or columns.
fn parts(text: &str, from: CellKey) -> Option<Parts<'_>> {
    let signs = text.as_bytes();
    if !text.is_ascii() || signs.contains(&b'[') {
        return None;
    }
    let mut cells = Vec::new();
    // Where the text after the last cell begins, and whether that cell ends right before `at`.
    let (mut kept, mut at) = (0, 0);
    let mut last_was_cell = false;
    while let Some(&sign) = signs.get(at) {
        match sign {
            b'"' | b'\'' => {
                at += 1 + signs[at + 1..].iter().position(|next| *next == sign)? + 1;
                last_was_cell = false;
            }
            b':' => {
                // Both ends are single cells, the second one with a sheet of its own at most.
                if !last_was_cell {
                    return None;
                }
                at += 1;
                let end = signs[at..].iter().take_while(|sign| is_word(**sign)).count();
                cell(&signs[at..at + end], from)?;
            }
            sign if is_word(sign) => {
                let end = at + signs[at..].iter().take_while(|sign| is_word(**sign)).count();
                if signs.get(end) == Some(&b'(') && is_cell_callee(&text[at..end], ReferenceNotation::A1) {
                    return None;
                }
                let named = matches!(signs.get(end), Some(b'(' | b'!'));
                let found = if named { None } else { cell(&signs[at..end], from) };
                if let Some(cell) = found {
                    cells.push((&text[kept..at], cell));
                    kept = end;
                }
                last_was_cell = found.is_some();
                at = end;
            }
            _ => {
                last_was_cell = false;
                at += 1;
            }
        }
    }
    Some(Parts { cells, end: &text[kept..] })
}

/// The signs of names, numbers and cells; the dots of a trimmed range make its ends no cells here.
fn is_word(sign: u8) -> bool {
    sign.is_ascii_alphanumeric() || matches!(sign, b'$' | b'_' | b'.' | b'\\' | b'?')
}

impl Parts<'_> {
    /// How each cell lies to the one before it, which decides the order of a range's ends.
    fn order(&self, at: CellKey) -> impl Iterator<Item = [std::cmp::Ordering; 2]> + '_ {
        let place = move |cell: Cell| {
            let axis = |(kept, at): (bool, i64), from: u32| at + if kept { 0 } else { i64::from(from) };
            [axis(cell.row, at.row()), axis(cell.column, at.column())]
        };
        self.cells.windows(2).map(move |pair| {
            let (first, second) = (place(pair[0].1), place(pair[1].1));
            [first[0].cmp(&second[0]), first[1].cmp(&second[1])]
        })
    }
}

/// [`template_key`] of the formula `text`, without its `=`, with the order of its ranges' ends, which `$` lets differ
/// between copies (`$A$5:A3` and `$A$5:A7`). Formulas with the same key on one sheet differ only in the places of
/// their relative references, so what is true of the writing of one is true of the others. A formula that reads the
/// table around it has none, and neither has one with references in small letters.
pub fn written_alike_key(text: &str, at: CellKey) -> Option<String> {
    // The template reads `a1` as `A1`, which is written in another way.
    let small = |word: &str| word.bytes().any(|sign| sign.is_ascii_lowercase());
    if small(text) {
        let mut words = text.split(|sign: char| !sign.is_ascii() || !is_word(sign as u8)).filter(|word| small(word));
        if text.contains(':') || words.any(|word| cell(word.to_ascii_uppercase().as_bytes(), at).is_some()) {
            return None;
        }
    }
    let chars: Vec<char> = text.chars().collect();
    let FormulaTemplate { mut key, reads_own_table: false, .. } = formula_template(&chars, FormulaAnchor::new(at))? else {
        return None;
    };
    if text.contains('$') && text.contains(':') {
        for [row, column] in parts(text, at)?.order(at) {
            let _ = write!(key, "\u{2}{}{}", row as i8, column as i8);
        }
    }
    Some(key)
}

/// Copies of formulas, each kind read in full once.
#[derive(Default)]
pub struct Relocator {
    /// The formula of a cell, and whether a copy of it differs in its cells alone.
    plain: HashMap<CellKey, (String, bool)>,
}

impl Relocator {
    /// The copy in `to` of the formula `text` in `from`, as `relocated` gives it.
    pub fn relocated(
        &mut self, text: &str, from: CellKey, to: CellKey, relocated: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        let Some((known, plain)) = self.plain.get(&from) else {
            let copy = relocated()?;
            // A word that is spelled as a cell and names something else, a parameter of LET, has no `$`, so any move
            // of the formula shows it.
            if from != to {
                let plain = placed(text, from, to).as_ref() == Some(&copy);
                self.plain.insert(from, (text.to_owned(), plain));
            }
            return Some(copy);
        };
        if !plain || known != text { None } else { placed(text, from, to) }.or_else(relocated)
    }
}

/// `text` with its cells moved along from `from` to `to`; `None` when one leaves the sheet or a range turns round.
fn placed(text: &str, from: CellKey, to: CellKey) -> Option<String> {
    let parts = parts(text, from)?;
    if text.contains(':') && !parts.order(from).eq(parts.order(to)) {
        return None;
    }
    let mut out = String::with_capacity(text.len() + 8);
    for (before, cell) in &parts.cells {
        out.push_str(before);
        let axis = |(kept, at): (bool, i64), to: u32, most: u32| {
            let at = at + if kept { 0 } else { i64::from(to) };
            u32::try_from(at).ok().filter(|at| (1..=most).contains(at))
        };
        let (row, column) = (axis(cell.row, to.row(), MAX_ROWS)?, axis(cell.column, to.column(), MAX_COLUMNS)?);
        let dollar = |kept: bool| if kept { "$" } else { "" };
        let _ = write!(out, "{}{}{}{row}", dollar(cell.column.0), column_letters(column), dollar(cell.row.0));
    }
    out.push_str(parts.end);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_func::value::{IdAllocator, SheetId};

    fn cells() -> impl Fn(u32, u32) -> CellKey {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = ids.issue().unwrap();
        move |row, column| CellKey::new(sheet, row, column).unwrap()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn copies_are_alike_until_a_range_turns_round() {
        let at = cells();
        let key = |text: &str, row| written_alike_key(text, at(row, 3));
        assert_eq!(key("A1*2", 1), key("A9*2", 9));
        assert_eq!(key("SUM($A$1:A2)", 2), key("SUM($A$1:A9)", 9));
        assert_ne!(key("SUM($A$5:A6)", 6), key("SUM($A$5:A4)", 4));
        assert_ne!(key("SUM($A$5:A6)", 6), key("SUM($A$5:A5)", 5));
        for text in ["a1*2", "SUM($a1)", "SUM(a:b)", "sum(A1:B2)"] {
            assert_eq!(key(text, 1), None, "{text}");
        }
        assert_eq!(key("sum(A1)&\"x\"", 1), key("sum(A2)&\"x\"", 2));
        assert_eq!(key("[@Qty]*2", 1), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_cells_of_a_formula_move_along() {
        let at = cells();
        let moved = |text: &str| placed(text, at(5, 5), at(7, 6));
        for (text, copy) in [
            ("A1*2+$B$1", Some("B3*2+$B$1")),
            ("IF($A1>B$2,\"A1\",'A1'!C3)&Data!D4", Some("IF($A3>C$2,\"A1\",'A1'!D5)&Data!E6")),
            ("SUM(A1:B2,Data!C3:C4)", Some("SUM(B3:C4,Data!D5:D6)")),
            ("LOG10(E5)+1E5+TAX2026", Some("LOG10(F7)+1E5+TAY2028")),
            ("XFD1", None),
            ("A1048576", None),
            ("SUM($A$6:A5)", None),
            ("SUM(A:A)", None),
            ("SUM(1:1)", None),
            ("SUM(A1:.B2)", None),
            ("LOG11(4)", None),
            ("Sales[Qty]", None),
            ("\u{e9}+A1", None),
        ] {
            assert_eq!(moved(text).as_deref(), copy, "{text}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_kind_of_formula_is_read_in_full_once() {
        let at = cells();
        let mut copies = Relocator::default();
        let mut full = 0;
        for row in 2..100 {
            let copy = copies.relocated("A1*2", at(1, 3), at(row, 3), || {
                full += 1;
                Some(format!("A{row}*2"))
            });
            assert_eq!(copy, Some(format!("A{row}*2")));
        }
        // A parameter that is spelled as a cell stays.
        for row in 2..100 {
            let copy = copies.relocated("LET(A1,2,A1)", at(1, 4), at(row, 4), || {
                full += 1;
                Some("LET(A1,2,A1)".into())
            });
            assert_eq!(copy.as_deref(), Some("LET(A1,2,A1)"));
        }
        assert_eq!(full, 1 + 98);
    }
}

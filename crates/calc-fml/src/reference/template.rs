//! A formula's template: its text with every A1 reference written as what it means at its anchor
//! (an absolute coordinate, or an offset from the anchor), so the formulas a fill or a shared
//! formula copies across a range, whose texts differ only in how their relative references are
//! spelled, have one template.
//!
//! Two formulas on one sheet with one template compile to the same plan: their tokens are the
//! same but for reference tokens that bind to equal operands (the binder reads a reference only
//! through the same speller, `notation::a1`), and the parser sees only the tokens' kinds and the
//! texts the template keeps. A caller that keeps plans by template can therefore skip parsing and
//! compiling a formula whose template it has compiled before (OxCalc's per-template plan cache,
//! `src/oxcalc-core/src/grid/machine/r1c1_plan.rs` at commit 1bd514ef, keyed the same way; its
//! separate fast-path evaluator is not ported: plans are CalcFml's).
//!
//! Text the template cannot be sure of has none: a number beside a `:` (a row reference such as
//! `1:3`, which the A1 speller would read relative to the anchor).
//!
//! What a formula reads can also depend on more than its text and its offsets, and the template
//! says so rather than leave it to the caller to guess (dc-05w1k):
//!
//! - the first name of an unquoted sheet span (`A:C!$A$1`, `Jan:Dec!A1`) is spelled like a column
//!   or a cell, so it is kept both as written and by its offset: two formulas share a template
//!   only when the text is the same whichever way the binder reads it;
//! - a structured reference that names no table (`[Qty]`, `[@Qty]`) belongs to the table that
//!   holds its formula ([`FormulaTemplate::reads_own_table`]).

use super::notation::{self, Spelled};
use super::{AxisRef, FormulaAnchor};
use crate::syntax::{TokenKind, lex_chars};

/// The template of the formula `text`, in A1 notation, anchored at `anchor`; `None` when the text
/// holds a construct the template cannot be sure of. The template does not name the anchor's
/// sheet: a caller keeps templates per sheet, since a sheet's own defined names and unqualified
/// references depend on it.
pub fn template_key(text: &str, anchor: FormulaAnchor) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    template_key_of_chars(&chars, anchor)
}

/// [`template_key`] of a formula's text already decoded into characters (dc-dxm: the engine
/// decodes a stored formula's UTF-16 text into characters once, for its template and, when the
/// template is new, its compilation).
pub fn template_key_of_chars(chars: &[char], anchor: FormulaAnchor) -> Option<String> {
    formula_template(chars, anchor).map(|template| template.key)
}

/// A formula's template and what else its meaning depends on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaTemplate {
    /// The template's text ([`template_key`]).
    pub key: String,
    /// Whether the formula's text has this key at any position on the anchor's worksheet.
    pub position_independent: bool,
    /// Whether the formula holds a bracket group that names no table (`[Qty]`), which is read in
    /// the table that contains the formula: formulas in two tables share a key and not a meaning,
    /// so a caller that keeps plans adds that table to the key.
    pub reads_own_table: bool,
}

/// The template of the formula `chars` with what else its meaning depends on; `None` as
/// [`template_key`].
pub fn formula_template(chars: &[char], anchor: FormulaAnchor) -> Option<FormulaTemplate> {
    let tokens = lex_chars(chars);
    let mut position_independent = true;
    let mut reads_own_table = false;
    let mut key = String::with_capacity(chars.len() + 16);
    let mut word = String::new();
    // The `skip`-th token before (`step` -1) or after (`step` 1) a token, whitespace apart.
    let nth = |index: usize, step: isize, skip: usize| -> Option<TokenKind> {
        let mut at = index as isize + step;
        let mut left = skip;
        while at >= 0 && (at as usize) < tokens.len() {
            let kind = tokens[at as usize].0;
            if kind != TokenKind::Whitespace {
                if left == 0 {
                    return Some(kind);
                }
                left -= 1;
            }
            at += step;
        }
        None
    };
    let significant = |index: usize, step: isize| nth(index, step, 0);
    // The `.` of a trim reference (`A.:.A`) stands between an end and its `:`.
    let ends_range = |index: usize, step: isize| match nth(index, step, 0) {
        Some(TokenKind::Dot) => nth(index, step, 1) == Some(TokenKind::Colon),
        next => next == Some(TokenKind::Colon),
    };
    let at = anchor.cell();
    for (index, &(kind, start, end)) in tokens.iter().enumerate() {
        let beside_colon = ends_range(index, 1) || ends_range(index, -1);
        // `A` of `A:C!$A$1`; not of `Data!A1:Data!B2`, whose first end has its own qualifier.
        let opens_sheet_span = significant(index, 1) == Some(TokenKind::Colon)
            && nth(index, 1, 2) == Some(TokenKind::Bang)
            && significant(index, -1) != Some(TokenKind::Bang);
        // A bracket group before a `!` is a workbook (`[1]Sheet1!A1`).
        reads_own_table |=
            kind == TokenKind::BracketedQualifier && significant(index, 1) != Some(TokenKind::Bang);
        // A cell's spelling is a reference wherever it stands (no name looks like a cell), a
        // row's or a column's only as an end of a range: alone, `A` is a name.
        let spelled = match kind {
            // A sheet's name (`A1!B2` names sheet A1) is kept as written.
            TokenKind::Identifier if significant(index, 1) != Some(TokenKind::Bang) => {
                word.clear();
                word.extend(&chars[start..end]);
                if significant(index, 1) == Some(TokenKind::LParen) {
                    // A workbook qualifier selects a procedure, as binding does.
                    // Other bare cell callees carry relative operands too and
                    // must not share a plan at different relative coordinates.
                    if significant(index, -1) == Some(TokenKind::Bang)
                        || !super::is_cell_callee(&word, super::ReferenceNotation::A1)
                    {
                        None
                    } else {
                        notation::a1(&word, at.row(), at.column())
                    }
                } else {
                    match notation::a1(&word, at.row(), at.column()) {
                        Some(spelled @ Spelled::Cell(_)) => Some(spelled),
                        Some(spelled @ (Spelled::Row(_) | Spelled::Column(_))) if beside_colon => {
                            Some(spelled)
                        }
                        _ => None,
                    }
                }
            }
            TokenKind::Number if beside_colon => return None,
            _ => None,
        };
        key.push(char::from(b'A' + kind as u8));
        let as_written = spelled.is_none() || opens_sheet_span;
        if as_written {
            key.push('\u{1}');
            key.extend(&chars[start..end]);
            key.push('\u{1}');
        }
        if let Some(spelled) = spelled {
            key.push('<');
            match spelled {
                Spelled::Cell(cell) => {
                    key.push('c');
                    position_independent &= matches!(cell.row, AxisRef::Absolute(_))
                        && matches!(cell.column, AxisRef::Absolute(_));
                    push_axis(&mut key, cell.row);
                    push_axis(&mut key, cell.column);
                }
                Spelled::Row(row) => {
                    key.push('r');
                    position_independent &= matches!(row, AxisRef::Absolute(_));
                    push_axis(&mut key, row);
                }
                Spelled::Column(column) => {
                    key.push('k');
                    position_independent &= matches!(column, AxisRef::Absolute(_));
                    push_axis(&mut key, column);
                }
                Spelled::OutsideGrid(_) => unreachable!("kept as written"),
            }
            key.push('>');
        }
    }
    Some(FormulaTemplate {
        key,
        position_independent,
        reads_own_table,
    })
}

/// Appends an axis to a template: `$` and the coordinate, or `~` and the offset, in decimal
/// (written digit by digit rather than through the formatter, dc-dxm: the formatter was a tenth
/// of binding a workbook in the browser).
fn push_axis(key: &mut String, axis: AxisRef) {
    let (mark, negative, magnitude) = match axis {
        AxisRef::Absolute(index) => ('$', false, index),
        AxisRef::Relative(offset) => ('~', offset < 0, offset.unsigned_abs()),
    };
    key.push(mark);
    if negative {
        key.push('-');
    }
    let mut digits = [0u8; 10];
    let mut at = digits.len();
    let mut rest = magnitude;
    loop {
        at -= 1;
        digits[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    for digit in &digits[at..] {
        key.push(char::from(*digit));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_func::value::{CellKey, IdAllocator, SheetId};

    fn anchor(row: u32, column: u32) -> FormulaAnchor {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        FormulaAnchor::new(CellKey::new(ids.issue().unwrap(), row, column).unwrap())
    }

    /// dc-dxm: an axis is written as the formatter wrote it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_dxm__axes_are_written_as_the_formatter_wrote_them() {
        for index in [0u32, 1, 9, 10, 99, 1_048_576, u32::MAX] {
            let mut key = String::new();
            push_axis(&mut key, AxisRef::Absolute(index));
            assert_eq!(key, format!("${index}"));
        }
        for offset in [0i32, 1, -1, 9, -10, 16_383, -1_048_575, i32::MIN, i32::MAX] {
            let mut key = String::new();
            push_axis(&mut key, AxisRef::Relative(offset));
            assert_eq!(key, format!("~{offset}"));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn position_independence_requires_absolute_axes() {
        let at = anchor(15, 4);
        let inspect = |formula: &str| formula_template(&formula.chars().collect::<Vec<_>>(), at);
        assert!(inspect("ROW()*4+15").unwrap().position_independent);
        assert!(inspect("Data!$A$1").unwrap().position_independent);
        assert!(!inspect("Data!$A1").unwrap().position_independent);
        assert!(!inspect("R2(10)").unwrap().position_independent);
        assert!(inspect("SUM(1:3)").is_none());
    }

    /// A filled formula has one template down its column; an absolute reference, another
    /// function, another relative offset or a row range does not.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn copies_share_a_template() {
        let key = |text: &str, row, column| template_key(text, anchor(row, column));
        assert_eq!(key("=A1*2+$B$1", 1, 3), key("=A9*2+$B$1", 9, 3));
        assert_eq!(key("=SUM(A1:B2)", 3, 3), key("=SUM(B2:C3)", 4, 4));
        assert_ne!(key("=A1*2", 1, 3), key("=A1*2", 2, 3));
        assert_ne!(key("=$A$1", 1, 1), key("=$A$2", 2, 1));
        // LOG10 is a builtin; LOG11 is a bare cell callee.
        assert_ne!(key("=LOG10(4)", 1, 1), key("=LOG11(4)", 1, 2));
        assert_eq!(key("=LOG10(4)", 1, 1), key("=LOG10(4)", 2, 2));
        assert_ne!(key("=A1(2)", 1, 2), key("=A1(2)", 1, 3));
        assert_eq!(key("=A1(2)", 1, 2), key("=B1(2)", 1, 3));
        assert_eq!(key("=Module1.A1(2)", 1, 2), key("=Module1.A1(2)", 1, 3));
        assert_eq!(
            key("='Book.xlsm'!A1(2)", 1, 2),
            key("='Book.xlsm'!A1(2)", 1, 3)
        );
        assert_eq!(key("=SUM(1:3)", 1, 1), None);
        assert_ne!(key("=\"A1\"", 1, 1), key("=\"A2\"", 2, 1));
        // A lone column's letters are a name: A in column 1 and B in column 2 differ.
        assert_ne!(key("=A+1", 1, 1), key("=B+1", 1, 2));
        assert_eq!(key("=SUM(A:A)", 1, 2), key("=SUM(B:B)", 1, 3));
        // A sheet named like a cell is kept as written.
        assert_ne!(key("=A1!B2", 1, 1), key("=A2!B3", 2, 1));
        assert_eq!(key("=Data!B2", 1, 1), key("=Data!B3", 2, 1));
    }

    /// dc-05w1k: sheet names spelled like columns or cells at equal offsets from their formulas
    /// are different sheets. A fill down keeps its shared template, and so does a range whose two
    /// ends are qualified.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_sheet_span_keeps_its_names() {
        let key = |text: &str, row, column| template_key(text, anchor(row, column)).unwrap();
        for (one, other) in [
            ("=SUM(A:C!$A$1)", "=SUM(B:C!$A$1)"),
            ("=SUM(A : C!$A$1)", "=SUM(B : C!$A$1)"),
            ("=SUM(Jan:Dec!$A$1)", "=SUM(Jao:Dec!$A$1)"),
            ("=SUM(S1:S3!$A$1)", "=SUM(T1:S3!$A$1)"),
        ] {
            assert_ne!(key(one, 5, 5), key(other, 5, 6), "{one} {other}");
        }
        assert_eq!(key("=SUM(Jan:Dec!A1)", 5, 5), key("=SUM(Jan:Dec!A2)", 6, 5));
        assert_eq!(key("=SUM(D!A1:D!B2)", 5, 5), key("=SUM(D!A2:D!B3)", 6, 5));
    }

    /// dc-05w1k: the ends of a trimmed column range are offsets, as an untrimmed range's are, and
    /// a trimmed row range has no template.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_trimmed_range_is_read_as_a_range() {
        let key = |text: &str, row, column| template_key(text, anchor(row, column));
        for trimmed in ["=ROWS(A.:.A)", "=ROWS(A.:A)", "=ROWS(A:.A)"] {
            assert_ne!(key(trimmed, 1, 3), key(trimmed, 1, 4), "{trimmed}");
            let moved = trimmed.replace('A', "B");
            assert_eq!(key(trimmed, 1, 3), key(&moved, 1, 4), "{trimmed}");
        }
        for rows in ["=ROWS(1.:.3)", "=ROWS(1:.3)", "=ROWS(1.:3)"] {
            assert_eq!(key(rows, 1, 1), None, "{rows}");
        }
    }

    /// dc-05w1k: only a bracket group that names no table and no workbook depends on the table
    /// around the formula.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_unqualified_selector_reads_its_own_table() {
        let own = |text: &str| {
            formula_template(&text.chars().collect::<Vec<_>>(), anchor(2, 2))
                .unwrap()
                .reads_own_table
        };
        for text in [
            "=SUM([Qty])",
            "=[@Qty]*2",
            "=SUM(Data![Qty])",
            "=[[#This Row],[Qty]]",
        ] {
            assert!(own(text), "{text}");
        }
        for text in [
            "=SUM(Sales[Qty])",
            "=Sales[@Qty]",
            "=[1]Data!A1",
            "=A1",
            "=\"[Qty]\"",
        ] {
            assert!(!own(text), "{text}");
        }
    }
}

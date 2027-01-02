//! An entered formula's references as Excel writes them. Excel holds references by their coordinates and writes a
//! formula anew when it is entered: cells in capitals, a range from its first corner, a sheet by its own name.

use super::notation;
use super::transform::{format_sheet_qualifier, format_sheet_span_qualifier, ordered_ends, unquoted};
use crate::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, Token, TokenKind};
use std::collections::BTreeMap;

/// The formula `text`, with its `=`, with each reference as Excel writes it, `None` when nothing changes.
/// `sheet` gives the own spelling of the sheet a name finds. Measured on Excel 16.0.20625:
/// `=SUM($4:$3)` is `=SUM($3:$4)` and `=SUM(D6:$C6)` is `=SUM($C6:D6)` (engine cases fuzz-4a8097d00f3c02ef and
/// fuzz-7cbde36a4900cfea, dc-v3ikr.6), `='my sheet'!A2` is `='My Sheet'!A2` and `=S1!A2` is `='S1'!A2` (case
/// sheet-names, dc-u1bk0), `=SUM('Data:Data'!A1)` is `=SUM(Data!A1)` (dc-v3ikr.24), and `=sum( a1 : a2 )` has
/// `A1:A2` (dc-piw0.10 Q16).
pub fn written_references(text: &str, sheet: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let tree = crate::parse_formula(text);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    let mut edits: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    let mut write = |token: &Token, new: String| {
        if new != token.text() {
            edits.insert(token.span().start, (token.span().end(), new));
        }
    };
    let mut pending = vec![tree.root()];
    let mut parents_first = Vec::new();
    while let Some(node) = pending.pop() {
        parents_first.push(node);
        pending.extend(node.child_nodes());
    }
    // A range's edit of its ends replaces the edit that each end makes alone.
    for node in parents_first.into_iter().rev() {
        match node.kind() {
            SyntaxKind::IdentifierExpr => {
                if let [SyntaxChild::Token(token)] = node.children()
                    && notation::a1_cell(token.text())
                {
                    write(token, token.text().to_ascii_uppercase());
                }
            }
            SyntaxKind::RangeExpr | SyntaxKind::TrimRangeExpr => {
                let ends: Vec<_> = node.child_nodes().collect();
                if let [first, last] = ends[..]
                    && let (Some(first), Some(last)) = (end_token(first), end_token(last))
                    && let Some((mut low, mut high)) = ordered_ends(first.text(), last.text())
                {
                    // `Data!A4:Data!A2` is two cells and keeps their order (engine case ms-shiftends-reverse).
                    if ends[1].kind() == SyntaxKind::QualifiedReferenceExpr {
                        (low, high) = (first.text().to_owned(), last.text().to_owned());
                    }
                    write(first, low.to_ascii_uppercase());
                    write(last, high.to_ascii_uppercase());
                }
            }
            SyntaxKind::QualifiedReferenceExpr => {
                if let Some(SyntaxChild::Token(token)) = node.children().first()
                    && is_sheet_token(token)
                    && let Some(new) = qualifier(&unquoted(token.text()), sheet)
                {
                    write(token, new);
                }
            }
            SyntaxKind::SheetSpan3DReferenceExpr => {
                let tokens: Vec<_> = node
                    .children()
                    .iter()
                    .filter_map(|child| match child {
                        SyntaxChild::Token(token) if token.kind() != TokenKind::Bang => Some(token),
                        _ => None,
                    })
                    .collect();
                if let [first, colon, last] = tokens[..]
                    && is_sheet_token(first)
                    && is_sheet_token(last)
                    && let Some(new) = span(&unquoted(first.text()), &unquoted(last.text()), sheet)
                {
                    write(first, new);
                    write(colon, String::new());
                    write(last, String::new());
                }
            }
            _ => {}
        }
    }
    if edits.is_empty() {
        return None;
    }
    let mut units: Vec<u16> = text.encode_utf16().collect();
    for (start, (end, new)) in edits.into_iter().rev() {
        units.splice(start..end, new.encode_utf16());
    }
    String::from_utf16(&units).ok()
}

/// The qualifier and the name of each name with one (`Sheet1!Rate`, `'Book 1.xlsx'!Rate`, `[0]!Rate`) in a formula.
fn qualified_names(tree: &crate::syntax::SyntaxTree) -> Vec<(&Token, &Token)> {
    let mut pending = vec![tree.root()];
    let mut found = Vec::new();
    while let Some(node) = pending.pop() {
        pending.extend(node.child_nodes());
        if node.kind() == SyntaxKind::QualifiedReferenceExpr
            && let Some(SyntaxChild::Token(before)) = node.children().first()
            && let Some(target) = node.child_nodes().next()
            && target.kind() == SyntaxKind::IdentifierExpr
            && let [SyntaxChild::Token(name)] = target.children()
            && !notation::a1_cell(name.text())
        {
            found.push((before, name));
        }
    }
    found.sort_by_key(|(before, _)| before.span().start);
    found
}

/// The formula `text`, with its `=`, with each name of the workbook itself that is written after a sheet or the workbook
/// as a file has it, `[0]!Rate`; `None` when it has none. `own` says so for the qualifier, without quotes, and the name.
/// Excel writes `=Sheet1!Rate` so as it is entered, when the sheet has no such name and the workbook has
/// (16.0.20729, set 32 of 2 January 2027).
pub fn stored_workbook_names(text: &str, own: &dyn Fn(&str, &str) -> bool) -> Option<String> {
    if !text.contains('!') {
        return None;
    }
    let tree = crate::parse_formula(text);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    let mut units: Vec<u16> = text.encode_utf16().collect();
    let mut changed = false;
    for (before, name) in qualified_names(&tree).into_iter().rev() {
        if is_sheet_token(before) && own(&unquoted(before.text()), name.text()) {
            units.splice(before.span().start..name.span().start, "[0]!".encode_utf16());
            changed = true;
        }
    }
    changed.then(|| String::from_utf16(&units).ok()).flatten()
}

/// The formula `text` with `file`, the name of its workbook, in place of the `[0]` before a name, as Excel shows it:
/// `='heron-1.xlsx'!Rate`. `None` when it has none. `other` says for which names the file's name would mean something
/// else, a worksheet with such a name of its own: those keep `[0]`, which can be entered too.
pub fn shown_workbook_names(text: &str, file: &str, other: &dyn Fn(&str) -> bool) -> Option<String> {
    if !text.contains("[0]!") {
        return None;
    }
    let tree = crate::parse_formula(text);
    let simple = file.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
        && file.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && !notation::a1_cell(file);
    let file = if simple { format!("{file}!") } else { format!("'{}'!", file.replace('\'', "''")) };
    let mut units: Vec<u16> = text.encode_utf16().collect();
    let mut changed = false;
    for (before, name) in qualified_names(&tree).into_iter().rev() {
        if matches!(before.text(), "[0]" | "[0]!") && !other(name.text()) {
            units.splice(before.span().start..name.span().start, file.encode_utf16());
            changed = true;
        }
    }
    changed.then(|| String::from_utf16(&units).ok()).flatten()
}

/// The formula `text`, with its `=`, with each range over every row as its columns and each over every column as its
/// rows, `None` when it has none. Excel shows and saves `=ROWS(A1:A1048576)` as `=ROWS(A:A)` and `=COLUMNS(A1:XFD1)`
/// as `=COLUMNS(1:1)`, but fills the former down as `#REF!`, so the stored text keeps its ends. With only one end
/// fixed, `A1:A$1048576`, it stays as it is (Excel 16.0.20729, engine cases other-copyedge-*).
pub fn whole_lines(text: &str) -> Option<String> {
    let edge = |edge: &str| text.as_bytes().windows(edge.len()).any(|part| part.eq_ignore_ascii_case(edge.as_bytes()));
    if !text.contains(':') || !(edge("1048576") || edge("XFD")) {
        return None;
    }
    let tree = crate::parse_formula(text);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    // The column and the row of an end, each with its `$`.
    let parts = |token: &Token| {
        let text = token.text().to_ascii_uppercase();
        let digits = text.find(|sign: char| sign.is_ascii_digit())?;
        let row = digits - usize::from(text[..digits].ends_with('$') && digits > 1);
        notation::a1_cell(&text).then(|| (text[..row].to_owned(), text[row..].to_owned()))
    };
    let whole = |first: &str, last: &str, edge: &str, start: &str| {
        let fixed = first.starts_with('$');
        fixed == last.starts_with('$') && first.trim_start_matches('$') == start && last.trim_start_matches('$') == edge
    };
    let mut edits: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        pending.extend(node.child_nodes());
        let ends: Vec<_> = node.child_nodes().collect();
        if node.kind() == SyntaxKind::RangeExpr
            && let [first, last] = ends[..]
            && let (Some(first), Some(last)) = (end_token(first), end_token(last))
            && let (Some(low), Some(high)) = (parts(first), parts(last))
        {
            let (low, high) = if whole(&low.0, &high.0, "XFD", "A") {
                (low.1, high.1)
            } else if whole(&low.1, &high.1, "1048576", "1") {
                (low.0, high.0)
            } else {
                continue;
            };
            edits.insert(first.span().start, (first.span().end(), low));
            edits.insert(last.span().start, (last.span().end(), high));
        }
    }
    if edits.is_empty() {
        return None;
    }
    let mut units: Vec<u16> = text.encode_utf16().collect();
    for (start, (end, new)) in edits.into_iter().rev() {
        units.splice(start..end, new.encode_utf16());
    }
    String::from_utf16(&units).ok()
}

/// The token that spells one end of a range, after its qualifier when it has one.
fn end_token(end: &SyntaxNode) -> Option<&Token> {
    let end = match end.kind() {
        SyntaxKind::QualifiedReferenceExpr => end.child_nodes().last()?,
        _ => end,
    };
    match end.children() {
        [SyntaxChild::Token(token)] => Some(token),
        _ => None,
    }
}

fn is_sheet_token(token: &Token) -> bool {
    matches!(token.kind(), TokenKind::Identifier | TokenKind::QuotedIdentifier)
}

/// The qualifier that names the sheet or the run of sheets `name`.
fn qualifier(name: &str, sheet: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    match name.split_once(':') {
        Some((first, last)) => span(first, last, sheet),
        None => sheet(name).map(|name| format_sheet_qualifier(&name)),
    }
}

/// A run of sheets.
fn span(first: &str, last: &str, sheet: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let (first, last) = (sheet(first)?, sheet(last)?);
    Some(format_sheet_span_qualifier(&first, &last))
}

#[cfg(test)]
mod tests {
    use super::{whole_lines, written_references};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_range_over_every_row_or_column_shows_as_columns_or_rows() {
        for (text, shown) in [
            ("=ROWS(A1:A1048576)", "=ROWS(A:A)"),
            ("=COLUMNS(A1:XFD1)", "=COLUMNS(1:1)"),
            ("=ROWS($A$1:$B$1048576)", "=ROWS($A:$B)"),
            ("=ROWS('My Data'!A1:A1048576)&\"A1:A1048576\"", "=ROWS('My Data'!A:A)&\"A1:A1048576\""),
        ] {
            assert_eq!(whole_lines(text).as_deref(), Some(shown), "{text}");
        }
        for text in ["=ROWS(A1:A$1048576)", "=ROWS(A2:A1048576)", "=ROWS(A1:A1048575)", "=COLUMNS(B1:XFD1)", "=A1048576", "=ROWS(A:A)"] {
            assert_eq!(whole_lines(text), None, "{text}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn references_are_written_as_excel_writes_them() {
        let sheet = |name: &str| {
            ["Data", "My Sheet", "S1", "R"].into_iter().find(|sheet| sheet.eq_ignore_ascii_case(name)).map(str::to_owned)
        };
        for (typed, written) in [
            ("=SUM($4:$3)", "=SUM($3:$4)"),
            ("=SUM(D6:$C6)", "=SUM($C6:D6)"),
            ("=H14:H$13", "=H$13:H14"),
            ("=SUM(d$9:$c3)", "=SUM($C3:D$9)"),
            ("=SUM($d:b)", "=SUM(B:$D)"),
            ("=SUM(data!c7:data!c3)", "=SUM(Data!C7:Data!C3)"),
            ("=S1!a2+1", "='S1'!A2+1"),
            ("='my sheet'!A2*2", "='My Sheet'!A2*2"),
            ("='data'!C7:C3", "=Data!C3:C7"),
            ("=SUM('Data:Data'!C$12:$C$14)", "=SUM(Data!C$12:$C$14)"),
            ("=SUM(data:DATA!A1)", "=SUM(Data!A1)"),
            ("=SUM('data:my sheet'!A1)", "=SUM('Data:My Sheet'!A1)"),
            ("=r!$A$1*2", "='R'!$A$1*2"),
            // Trimmed ranges keep their operator, and each `$` its row or column (dc-bm50s).
            ("=ROWS(A4:.B1)", "=ROWS(A1:.B4)"),
            ("=ROWS(A4.:B1)", "=ROWS(A1.:B4)"),
            ("=ROWS(B1.:.A4)", "=ROWS(A1.:.B4)"),
            ("=ROWS($B4:.A$1)", "=ROWS(A$1:.$B4)"),
            ("=ROWS(B:.A)", "=ROWS(A:.B)"),
            ("=ROWS(3.:1)", "=ROWS(1.:3)"),
            ("=ROWS(Data!A4:.B1)", "=ROWS(Data!A1:.B4)"),
        ] {
            assert_eq!(written_references(typed, &sheet).as_deref(), Some(written), "{typed}");
        }
        for kept in ["=SUM(A1:B2)", "=SUM(Data!C7:Data!C3)", "=Data!Rate", "=Other!A1", "=\"b1:a1\"", "=LOG10(3)", "=A$2:$A2", "=[1]data!A1"] {
            assert_eq!(written_references(kept, &sheet), None, "{kept}");
        }
    }
}

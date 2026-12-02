//! Paste and detach: a formula copied from a workbook refers to cells this session does not have.
//! [`detach`] rewrites each distinct reference into a named local test input, in one rewrite the
//! caller shows before applying it: `=XLOOKUP(F2,$A$2:$A$99,$D$2:$D$99)` becomes
//! `=LET(in_F2,0,in_A2_A99,{0;0;0},in_D2_D99,{0;0;0},XLOOKUP(in_F2,in_A2_A99,in_D2_D99))`, the
//! placeholders being values to fill in. The same reference (with or without `$`) is one input.
//!
//! The rewrite changes what the formula reads, so it is not offered where it would change what
//! the formula means: functions that read the workbook itself (ROW, COLUMN, OFFSET, INDIRECT,
//! CELL and the like), spill references, and references built with the union, intersection or
//! sheet-span operators are refused with the reason, and nothing is rewritten.

use calc_fml::parse_formula;
use calc_fml::syntax::{SyntaxChild, SyntaxKind, SyntaxNode};

/// How many rows or columns of placeholder an array input carries at most.
pub const PLACEHOLDER_EXTENT: u32 = 3;

/// One reference the rewrite turned into an input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetachedInput {
    /// The LET name the formula now reads.
    pub name: String,
    /// The reference as first written, e.g. `$A$2:$A$99`.
    pub reference: String,
    /// The placeholder the name starts with: `0`, or an array literal.
    pub placeholder: String,
    /// Whether the reference is an area (the input is an array to fill in).
    pub array: bool,
    /// How many times the formula used the reference.
    pub uses: usize,
}

/// The rewrite of a pasted formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detached {
    /// The formula after the rewrite (with its `=`).
    pub formula: String,
    /// The inputs, in order of first use.
    pub inputs: Vec<DetachedInput>,
}

/// Functions that read the workbook's own layout or state, so a value in place of the reference
/// would change their answer.
const WORKBOOK_ONLY: &[&str] = &[
    "ROW", "COLUMN", "ROWS", "COLUMNS", "AREAS", "OFFSET", "INDIRECT", "CELL", "SHEET", "SHEETS",
    "FORMULATEXT", "ISFORMULA", "INFO", "HYPERLINK", "GETPIVOTDATA", "ISREF",
];

/// What the Explorer offers for the formula in its field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Every reference is in the scratch grid (or there are none): nothing to detach.
    Nothing,
    /// A reference lies outside the scratch grid; this rewrite makes each a named input.
    Rewrite(Detached),
    /// A reference lies outside the scratch grid, but the formula cannot be detached, and why.
    Refused(Vec<String>),
}

/// The offer for `formula`: made only when it refers to a cell the scratch grid
/// ([`crate::grid`]) does not have, or to another sheet.
pub fn offer(formula: &str) -> Offer {
    if !references_outside_grid(formula) {
        return Offer::Nothing;
    }
    match detach(formula) {
        Ok(rewrite) => Offer::Rewrite(rewrite),
        Err(why) => Offer::Refused(why),
    }
}

fn references_outside_grid(formula: &str) -> bool {
    let tree = parse_formula(formula);
    let Some(expression) = tree.expression() else {
        return false;
    };
    let mut stack = vec![expression];
    while let Some(node) = stack.pop() {
        if matches!(
            node.kind(),
            SyntaxKind::IdentifierExpr | SyntaxKind::RangeExpr | SyntaxKind::QualifiedReferenceExpr
        ) && let Some(key) = reference_key(&node.text())
        {
            if !in_grid(&key) {
                return true;
            }
            continue;
        }
        for child in node.children() {
            if let SyntaxChild::Node(inner) = child {
                stack.push(inner);
            }
        }
    }
    false
}

/// Whether a reference key is wholly inside the scratch grid.
fn in_grid(key: &str) -> bool {
    if key.contains('!') {
        return false;
    }
    key.split(':').all(|part| {
        cell(part).is_some_and(|(column, row)| column <= crate::grid::COLUMNS && row <= crate::grid::ROWS)
    })
}

/// Rewrites `formula`'s references into named inputs, or says why it cannot.
pub fn detach(formula: &str) -> Result<Detached, Vec<String>> {
    let tree = parse_formula(formula);
    if let Some(first) = tree.diagnostics().first() {
        return Err(vec![format!("the formula does not parse: {first:?}")]);
    }
    let Some(expression) = tree.expression() else {
        return Err(vec!["there is no formula to detach".to_owned()]);
    };
    let mut refusals: Vec<String> = Vec::new();
    // (utf-16 start, len, key) of each reference to replace.
    let mut found: Vec<(usize, usize, String, String)> = Vec::new();
    let mut stack: Vec<&SyntaxNode> = vec![expression];
    while let Some(node) = stack.pop() {
        match node.kind() {
            SyntaxKind::IdentifierExpr
            | SyntaxKind::RangeExpr
            | SyntaxKind::QualifiedReferenceExpr => {
                let text = node.text();
                if let Some(key) = reference_key(&text) {
                    let span = node.span();
                    found.push((span.start, span.len, key, text));
                    continue;
                }
                if node.kind() != SyntaxKind::IdentifierExpr {
                    refusals.push(format!(
                        "{text} is built with a reference operator; Formula Explorer has no workbook to resolve it"
                    ));
                }
            }
            SyntaxKind::CallExpr => {
                let name = call_name(node);
                if WORKBOOK_ONLY.contains(&name.as_str()) {
                    refusals.push(format!(
                        "{name} reads the workbook itself (the cell's place or state), so it still needs one: not detached"
                    ));
                }
            }
            SyntaxKind::PostfixExpr => {
                let text = node.text();
                if text.ends_with('#') {
                    refusals.push(format!("{text} is a spill reference, which needs the cell that spills"));
                }
            }
            SyntaxKind::SheetSpan3DReferenceExpr | SyntaxKind::IntersectionExpr | SyntaxKind::UnionExpr => {
                refusals.push(format!("{} combines references; not detached", node.text()));
            }
            _ => {}
        }
        for child in node.children().iter().rev() {
            if let SyntaxChild::Node(inner) = child {
                stack.push(inner);
            }
        }
    }
    refusals.dedup();
    if !refusals.is_empty() {
        return Err(refusals);
    }
    found.sort_by_key(|entry| entry.0);

    let mut inputs: Vec<DetachedInput> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    let mut names_for: Vec<usize> = Vec::new();
    for (_, _, key, text) in &found {
        let index = match keys.iter().position(|known| known == key) {
            Some(index) => {
                inputs[index].uses += 1;
                index
            }
            None => {
                let (rows, cols) = extent(key);
                let array = rows != 1 || cols != 1 || key.contains(':');
                let placeholder = if array {
                    placeholder_array(rows, cols)
                } else {
                    "0".to_owned()
                };
                keys.push(key.clone());
                inputs.push(DetachedInput {
                    name: input_name(key),
                    reference: text.clone(),
                    placeholder,
                    array,
                    uses: 1,
                });
                inputs.len() - 1
            }
        };
        names_for.push(index);
    }
    if inputs.is_empty() {
        return Err(vec!["the formula has no cell references to detach".to_owned()]);
    }

    // Splice the names in from the back so earlier spans stay valid.
    let mut units: Vec<u16> = formula.encode_utf16().collect();
    for ((start, len, _, _), index) in found.iter().zip(&names_for).rev() {
        let name: Vec<u16> = inputs[*index].name.encode_utf16().collect();
        units.splice(*start..start + len, name);
    }
    let body = String::from_utf16_lossy(&units);
    let body = body.trim_start().strip_prefix('=').unwrap_or(&body).trim();
    let mut out = String::from("=LET(");
    for input in &inputs {
        out.push_str(&format!("{},{},", input.name, input.placeholder));
    }
    out.push_str(body);
    out.push(')');
    Ok(Detached { formula: out, inputs })
}

fn call_name(node: &SyntaxNode) -> String {
    let mut name = String::new();
    for child in node.children() {
        match child {
            SyntaxChild::Token(token) => name.push_str(token.text()),
            SyntaxChild::Node(_) => break,
        }
    }
    let upper = name.to_ascii_uppercase();
    upper.strip_prefix("_XLFN.").unwrap_or(&upper).trim_start_matches("_XLWS.").to_owned()
}

/// A canonical key (no `$`, upper case) when `text` is a cell, area, whole-column or whole-row
/// reference, optionally with a sheet qualifier; none otherwise.
fn reference_key(text: &str) -> Option<String> {
    let (sheet, body) = match text.rfind('!') {
        Some(at) => (Some(&text[..at]), &text[at + 1..]),
        None => (None, text),
    };
    let body: String = body.replace('$', "").to_ascii_uppercase();
    let parts: Vec<&str> = body.split(':').collect();
    let ok = match parts.as_slice() {
        [one] => cell(one).is_some(),
        [a, b] => {
            (cell(a).is_some() && cell(b).is_some())
                || (column(a).is_some() && column(b).is_some())
                || (row(a).is_some() && row(b).is_some())
        }
        _ => false,
    };
    if !ok {
        return None;
    }
    Some(match sheet {
        Some(sheet) => format!("{}!{body}", sheet.to_ascii_uppercase()),
        None => body,
    })
}

fn column(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 3 || !text.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let n = text.bytes().fold(0u32, |acc, b| acc * 26 + u32::from(b - b'A' + 1));
    (n <= 16384).then_some(n)
}

fn row(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u32 = text.parse().ok()?;
    (1..=1_048_576).contains(&n).then_some(n)
}

fn cell(text: &str) -> Option<(u32, u32)> {
    let split = text.bytes().position(|b| b.is_ascii_digit())?;
    Some((column(&text[..split])?, row(&text[split..])?))
}

/// The (rows, columns) a reference key spans, each clamped to [`PLACEHOLDER_EXTENT`].
fn extent(key: &str) -> (u32, u32) {
    let body = key.rsplit('!').next().unwrap_or(key);
    let parts: Vec<&str> = body.split(':').collect();
    let clamp = |n: u32| n.clamp(1, PLACEHOLDER_EXTENT);
    match parts.as_slice() {
        [a, b] => {
            if let (Some((c1, r1)), Some((c2, r2))) = (cell(a), cell(b)) {
                (clamp(r1.abs_diff(r2) + 1), clamp(c1.abs_diff(c2) + 1))
            } else if let (Some(c1), Some(c2)) = (column(a), column(b)) {
                (PLACEHOLDER_EXTENT, clamp(c1.abs_diff(c2) + 1))
            } else if let (Some(r1), Some(r2)) = (row(a), row(b)) {
                (clamp(r1.abs_diff(r2) + 1), PLACEHOLDER_EXTENT)
            } else {
                (1, 1)
            }
        }
        _ => (1, 1),
    }
}

fn placeholder_array(rows: u32, cols: u32) -> String {
    let row = vec!["0"; cols as usize].join(",");
    format!("{{{}}}", vec![row; rows as usize].join(";"))
}

/// `in_` and the key with every character that is not a letter or digit as `_`: `in_A2_A99`.
fn input_name(key: &str) -> String {
    let mut name = String::from("in_");
    let mut last_sep = false;
    for ch in key.chars() {
        if ch.is_alphanumeric() {
            name.push(ch);
            last_sep = false;
        } else if !last_sep {
            name.push('_');
            last_sep = true;
        }
    }
    name.trim_end_matches('_').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InputValue, Session};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn xlookup_example_rewrites_to_named_inputs() {
        let d = detach("=XLOOKUP(F2,$A$2:$A$99,$D$2:$D$99)").unwrap();
        assert_eq!(
            d.formula,
            "=LET(in_F2,0,in_A2_A99,{0;0;0},in_D2_D99,{0;0;0},XLOOKUP(in_F2,in_A2_A99,in_D2_D99))"
        );
        assert_eq!(d.inputs.len(), 3);
        assert!(!d.inputs[0].array && d.inputs[1].array);
        assert_eq!(d.inputs[1].reference, "$A$2:$A$99");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn same_reference_twice_is_one_input() {
        let d = detach("=A1+$A$1*B1+a1").unwrap();
        assert_eq!(d.inputs.len(), 2);
        assert_eq!(d.inputs[0].uses, 3);
        assert_eq!(d.formula, "=LET(in_A1,0,in_B1,0,in_A1+in_A1*in_B1+in_A1)");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sheet_qualified_and_whole_column_references() {
        let d = detach("=SUM(Sheet2!A1:B2)+SUM(C:C)+SUM(3:4)").unwrap();
        assert_eq!(d.inputs.len(), 3);
        assert!(d.inputs.iter().all(|i| i.array));
        assert!(parse_formula(&d.formula).diagnostics().is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn workbook_only_functions_still_refuse() {
        for text in [
            "=ROW(A1)+1",
            "=COLUMN(B2)",
            "=OFFSET(A1,1,1)",
            "=INDIRECT(\"A1\")",
            "=CELL(\"address\",A1)",
            "=SUM(A1#)",
            "=SUM(A1:B2 B2:C3)",
        ] {
            let why = detach(text).unwrap_err();
            assert!(!why.is_empty(), "{text}");
        }
        assert!(detach("=ROW(A1)").unwrap_err()[0].contains("ROW"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn offer_only_for_references_outside_the_grid() {
        assert_eq!(offer("=A1+H12"), Offer::Nothing);
        assert_eq!(offer("=1+2"), Offer::Nothing);
        assert!(matches!(offer("=SUM(A1:A99)"), Offer::Rewrite(_)));
        assert!(matches!(offer("=Sheet2!A1"), Offer::Rewrite(_)));
        assert!(matches!(offer("=I1"), Offer::Rewrite(_)));
        assert!(matches!(offer("=ROW(A99)"), Offer::Refused(_)));
        assert_eq!(offer("=ROW(A1)"), Offer::Nothing);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn no_references_is_refused_not_rewritten() {
        assert!(detach("=1+2").is_err());
        assert!(detach("=(").is_err());
    }

    /// The rewrite runs through the session's own calculation and, with the placeholders filled
    /// in, gives what the original gives on the same cells.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn round_trip_calculates_like_the_original() {
        let mut session = Session::new("Sheet1").unwrap();
        for (cell, n) in [("A2", 1.0), ("A3", 2.0), ("A4", 3.0), ("B2", 10.0), ("B3", 20.0), ("B4", 30.0), ("D1", 2.0)] {
            session.set_input(cell, InputValue::number(n).unwrap()).unwrap();
        }
        let original = session.calculate_text("=XLOOKUP(D1,A2:A4,B2:B4)");
        let d = detach("=XLOOKUP(D1,A2:A4,B2:B4)").unwrap();
        let filled = d.formula
            .replace("in_D1,0", "in_D1,2")
            .replace("in_A2_A4,{0;0;0}", "in_A2_A4,{1;2;3}")
            .replace("in_B2_B4,{0;0;0}", "in_B2_B4,{10;20;30}");
        let detached = Session::new("Sheet1").unwrap().calculate_text(&filled);
        assert!(original.result.is_some() && original.diagnostics.is_empty());
        assert_eq!(format!("{:?}", original.result), format!("{:?}", detached.result));
    }
}

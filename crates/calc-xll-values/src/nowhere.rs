//! What Excel 16.0.20729 answers to calls of an add-in that lead nowhere, measured with the samples of its SDK (dc-unq82).

use crate::*;
use calc_value::{CalcValue, WorksheetErrorCode};

/// The value Excel gives, or the status beside #VALUE!, for a call that leads nowhere; `None` for every other call. It
/// is Excel's answer, not a refusal. `signature` is that of the worksheet function that asks, `command` says that a
/// command asks, and `is_open` whether a workbook of that name is open.
pub fn leads_nowhere(
    function: i32,
    operands: &[CalcValue],
    signature: Option<&XllSignature>,
    command: bool,
    is_open: impl Fn(&str) -> bool,
) -> Option<Result<CalcValue, i32>> {
    let plain = signature.is_some_and(|own| !own.macro_equivalent && !own.thread_safe);
    let error = |error| Some(Ok(CalcValue::error(error)));
    match (function, operands) {
        // It says that it wrote the cells, and leaves them as they are.
        (XL_SET, [cells] | [cells, _]) if plain && cells.as_reference().is_some() => Some(Ok(CalcValue::logical(true))),
        (XLF_EVALUATE, [expression]) => {
            let expression = expression.as_text()?.to_string_lossy().to_string();
            // `!A1` is of the active sheet, which only a command has.
            if plain && expression.starts_with('!') {
                return error(WorksheetErrorCode::Value);
            }
            let (book, rest) = expression.trim_start_matches('\'').strip_prefix('[')?.split_once(']')?;
            if rest.contains('!') && !is_open(book) { error(WorksheetErrorCode::Ref) } else { None }
        }
        (XL_UDF, [name, ..]) | (XL_SHEET_NM, [name]) if name.as_error().is_some() => Some(Err(INVALID_OPER)),
        (XL_DISABLE_MESSAGES | XL_ENABLE_MESSAGES, []) if command => Some(Ok(CalcValue::logical(true))),
        // DNA Calc has no toolbars, so none has this name.
        (XLF_GET_TOOLBAR, [_, name]) if command && name.as_text().is_some() => error(WorksheetErrorCode::Value),
        _ => None,
    }
}

/// Whether [`leads_nowhere`] looks at this call at all.
pub fn may_lead_nowhere(function: i32) -> bool {
    matches!(function, XL_SET | XLF_EVALUATE | XL_UDF | XL_SHEET_NM | XL_DISABLE_MESSAGES | XL_ENABLE_MESSAGES | XLF_GET_TOOLBAR)
}

/// Whether `expression` is nothing but the address of a cell, an area, rows or columns, with or without a sheet.
pub fn is_address(expression: &str) -> bool {
    let address = expression.trim().trim_start_matches('=').rsplit('!').next().unwrap_or_default();
    // The letters and digits of one end, without its dollar signs.
    let end = |text: &str| {
        let text = text.strip_prefix('$').unwrap_or(text);
        let letters = text.bytes().take_while(u8::is_ascii_alphabetic).count();
        let (column, row) = text.split_at(letters);
        let row = if letters > 0 { row.strip_prefix('$').unwrap_or(row) } else { row };
        let number = column.bytes().fold(0u32, |sum, letter| sum.saturating_mul(26).saturating_add(u32::from(letter.to_ascii_uppercase() - b'A') + 1));
        let digits = !row.is_empty() && row.bytes().all(|own| own.is_ascii_digit());
        let row_fits = digits && row.parse::<u32>().is_ok_and(|row| (1..=1_048_576).contains(&row));
        let whole = letters + row.len() > 0 && (row.is_empty() || row_fits) && number <= 16_384;
        whole.then_some((letters > 0, !row.is_empty()))
    };
    match address.split_once(':') {
        Some((first, last)) => end(first).is_some_and(|own| end(last) == Some(own)),
        None => end(address) == Some((true, true)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_address_is_told_from_other_expressions() {
        for address in ["A1", "$a$1", "=B2", "A1:XFD1048576", "A:C", "1:3", "Sheet1!A1", "'a!b'!$C2:D$4", "!A1"] {
            assert!(is_address(address), "{address}");
        }
        for other in ["", "A", "1", "A0", "XFE1", "A1048577", "A1+1", "SUM(A1)", "A1:B", "A:1", "Rate", "(A1,B2)", "\"A1\"", "A1#"] {
            assert!(!is_address(other), "{other}");
        }
    }
}

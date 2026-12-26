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

//! The text family fragment: the concatenation operator and its kernel.

use crate::call::{EvalServices, FunctionFault};
use crate::coerce;
use crate::kernel::{Exit, Site, Step};
use crate::value::{CalcValue, CoreRef, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText};

use calc_catalogue::operators::text::{CODE, CONCATENATE, ENTRIES as DECLARATIONS};

attach_eager_family! {
    code: CODE; declarations: DECLARATIONS;
    CONCATENATE => concatenate;
}

fn concatenate(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(CONCATENATE, services);
    let result = Site::finish(joined(&site, arguments, services.lotus_evaluation()));
    // The text of Excel's number past the largest raises the floating-point status
    // ([`crate::float_status`]; sweep280 lookup r10 SC:
    // `=IF(A2=1,ISERROR($Z$1&""),ISERROR(ROUND(5,0)))` over two records is 3, r11 R1:
    // `=IFERROR(($Z$1&""="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 1; CONCATENATE clears it again).
    if result.as_ref().is_ok_and(|value| !matches!(value.core_ref(), CoreRef::Error(_))) {
        for argument in arguments {
            crate::float_status::tested(services, argument);
        }
    }
    result
}

/// The operands' text joined, a number's text as coercion gives it. An operand's error is the
/// result, the left operand's first, before any operand is read as text: no operand's text can be
/// an error. A result longer than a cell holds is cut to its first 32767 UTF-16 code units, even
/// where the cut parts a surrogate pair. Only a top-level & in a cell was measured: the
/// mixed_operands rows of cfunc-m1.2's oracle workbook =C2&"b", with 32767 characters in C2, and
/// C1, with 32766 characters, joined with a text of the one character U+1F600. The cut of an &
/// whose result another operator or function reads is unmeasured.
fn joined(site: &Site<'_>, arguments: &[CalcValue], lotus: bool) -> Step<CalcValue> {
    site.scalar_operands(arguments)?;
    if let Some(code) = arguments
        .iter()
        .find_map(|argument| match argument.core_ref() {
            // A function value is #VALUE! (dc-effu3: RATE&"x").
            _ if argument.callable_value().is_some() => Some(crate::value::WorksheetErrorCode::Value),
            CoreRef::Error(code) => Some(code),
            _ => None,
        })
    {
        return Err(Exit::Error(code));
    }
    // A sheet with the Lotus evaluation option gives #VALUE! for an & operand that is not text:
    // a number, a logical or a blank (Excel 16.0.20625, en-ZA, ww35 `tev1b-matrix-live.tsv`:
    // `A5&"x"`, `A3&"x"`, `A4&"x"`, `5&"x"`, `1&2`). An operand's error still comes first.
    if lotus
        && arguments
            .iter()
            .any(|a| !matches!(a.core_ref(), CoreRef::Text(_)))
    {
        return Err(Exit::Error(crate::value::WorksheetErrorCode::Value));
    }
    let left = site.argument(0, coerce::text(&arguments[0]))?;
    let right = site.argument(1, coerce::text(&arguments[1]))?;
    let mut units = Vec::with_capacity(left.len() + right.len());
    units.extend_from_slice(&left);
    units.extend_from_slice(&right);
    // Measured for a top-level & only (see above).
    units.truncate(EXCEL_TEXT_MAX_UTF16_CODE_UNITS);
    Ok(CalcValue::text(ExcelText::from_utf16_code_units(units)))
}

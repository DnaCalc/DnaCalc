//! The information functions of Excel's macro language that an add-in calls by number: GET.CELL and the others, and
//! FORMULA.CONVERT, which reads the names and sheets of a workbook as they do.
use crate::numbers::*;
use crate::workbook::MacroWorkbook;
use calc_func::UserFunctionContext;
use calc_value::{CalcArray, CalcValue, ExcelText, WorksheetErrorCode};

/// The information functions, each with its number, the name a formula of a macro sheet or a defined name gives it, and
/// the most arguments it takes.
pub const INFORMATION: [(i32, &str, usize); 25] = [
    (XLF_TEXTREF, "TEXTREF", 2),
    (XLF_WINDOWS, "WINDOWS", 2),
    (XLF_DOCUMENTS, "DOCUMENTS", 2),
    (XLF_LINKS, "LINKS", 2),
    (XLF_GET_FORMULA, "GET.FORMULA", 1),
    (XLF_GET_NAME, "GET.NAME", 2),
    (XLF_NAMES, "NAMES", 3),
    (XLF_GET_DEF, "GET.DEF", 3),
    (XLF_GET_CHART_ITEM, "GET.CHART.ITEM", 3),
    (XLF_GET_BAR, "GET.BAR", 4),
    (XLF_GET_CELL, "GET.CELL", 2),
    (XLF_GET_WORKSPACE, "GET.WORKSPACE", 1),
    (XLF_GET_WINDOW, "GET.WINDOW", 2),
    (XLF_GET_DOCUMENT, "GET.DOCUMENT", 2),
    (XLF_GET_NOTE, "GET.NOTE", 3),
    (XLF_FORMULA_CONVERT, "FORMULA.CONVERT", 5),
    (XLF_GET_LINK_INFO, "GET.LINK.INFO", 4),
    (XLF_GET_OBJECT, "GET.OBJECT", 5),
    (XLF_GET_TOOLBAR, "GET.TOOLBAR", 2),
    (XLF_GET_TOOL, "GET.TOOL", 3),
    (XLF_GET_WORKBOOK, "GET.WORKBOOK", 2),
    (XLF_GET_MOVIE, "GET.MOVIE", 3),
    (XLF_GET_PIVOT_TABLE, "GET.PIVOT.TABLE", 2),
    (XLF_GET_PIVOT_FIELD, "GET.PIVOT.FIELD", 3),
    (XLF_GET_PIVOT_ITEM, "GET.PIVOT.ITEM", 4),
];

/// Whether a C API function number is one of the information functions.
pub fn is_information(function: i32) -> bool {
    INFORMATION.iter().any(|(number, ..)| *number == function)
}

/// Whether an information function gets more arguments than it takes, which a C API call answers with the status for a
/// wrong count (Excel 16.0.20625: GET.WORKSPACE with two arguments).
pub fn too_many_arguments(function: i32, count: usize) -> bool {
    INFORMATION.iter().any(|(number, _, most)| *number == function && count > *most)
}

/// Answer an information function. In a command `workbook` answers, in a worksheet function its formula's `context`,
/// and while an add-in opens or closes neither may be there. `registered` lists the add-ins' functions, each with its
/// file, its procedure and its type text.
pub fn information(
    function: i32,
    operands: &[CalcValue],
    workbook: Option<&dyn MacroWorkbook>,
    context: Option<&mut dyn UserFunctionContext>,
    registered: impl FnOnce() -> Vec<[String; 3]>,
) -> Result<CalcValue, (i32, String)> {
    let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
    if function == XLF_GET_WORKSPACE && let [item] = operands {
        // The host of the add-ins knows these without a workbook.
        match item.as_number() {
            Some(2.) => return Ok(text("16.0")),
            Some(44.) => {
                let rows: Vec<_> = registered().iter().map(|row| row.iter().map(|own| text(own)).collect()).collect();
                return Ok(CalcArray::from_rows(rows).map_or_else(|| CalcValue::error(WorksheetErrorCode::NA), CalcValue::array));
            }
            _ => {}
        }
    }
    match (workbook, context) {
        (Some(workbook), _) => workbook.look(function, operands),
        (None, Some(context)) => context.information(function, operands, None),
        (None, None) => Err((FAILED, format!("dc-9x1fr: macro function {function} needs a workbook"))),
    }
}

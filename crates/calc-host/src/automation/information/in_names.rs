//! The information functions in the formulas of defined names, the one place in a workbook that Excel takes them.
use super::*;
use calc_func::{UserFunction, UserFunctionContext};

#[derive(Debug)]
struct InName(i32);

impl UserFunction for InName {
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        Err(format!("{OWNER}: macro function {} needs a workbook", self.0))
    }
    fn call_with_context(&self, arguments: &[CalcValue], context: &mut dyn UserFunctionContext) -> Result<CalcValue, String> {
        // A name without `!` is one of this workbook here, and there is no menu bar. Excel
        // 16.0.20625 gives FALSE for every note.
        let named = arguments.first().and_then(CalcValue::as_text).map(|name| name.to_string_lossy()).filter(|name| self.0 == xlf::XLF_GET_NAME && !name.contains('!'));
        let mut arguments = arguments.to_vec();
        if let Some(name) = named {
            arguments[0] = text(&format!("!{name}"));
        }
        if self.0 == xlf::XLF_GET_NOTE || self.0 == xlf::XLF_GET_BAR && arguments.is_empty() {
            return Ok(CalcValue::logical(false));
        }
        let home = context.caller().map(|cell| cell.sheet());
        match context.information(self.0, &arguments, home) {
            // The add-in's status for a wrong number of arguments: a formula shows #VALUE!.
            Err((xlf::INVALID_COUNT, _)) => Ok(CalcValue::error(WorksheetErrorCode::Value)),
            answer => answer.map_err(|(_, why)| why),
        }
    }
}

/// Whether a formula calls an information function.
fn calls_one(formula: &str) -> bool {
    let formula = formula.to_ascii_uppercase();
    xlf::INFORMATION.iter().any(|(_, name, _)| {
        formula.match_indices(name).any(|(at, _)| {
            let before = formula[..at].chars().next_back();
            formula[at + name.len()..].starts_with('(') && !before.is_some_and(|own| own.is_alphanumeric() || matches!(own, '.' | '_'))
        })
    })
}

/// Give the workbook's defined names the information functions, if one of them asks for any and `functions` has none.
pub(crate) fn add_macro_functions(functions: &mut calc_fml::CallableTable, model: &ModelRoot) -> bool {
    if functions.holds_macro_functions() || !model.definitions().names().iter().any(|own| calls_one(&own.formula)) {
        return false;
    }
    for (number, name, _) in xlf::INFORMATION {
        functions.register_macro_function(name, Rc::new(InName(number))).expect("no other function has this provider");
    }
    true
}

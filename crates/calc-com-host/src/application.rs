//! Application services for the shared values-only profile, over the program's worksheet add-ins.
use crate::values;
use calc_object_model::{AutoArray, AutoArrayShape, AutoError, AutoValue, profile::ApplicationHost};
use calc_value::CalcValue;
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
};

/// The worksheet add-ins the program has loaded, as far as COM meets them.
pub trait WorksheetAddins {
    /// `Application.Run` of a function or command an add-in registered. The flag says that a number is a Long.
    fn run(&self, name: &str, arguments: &[CalcValue]) -> Result<(CalcValue, bool), String>;
    /// Record on the formula being calculated that a COM call of it was refused.
    fn record_refusal(&self, owner: &'static str);
    /// Whether the file at `path` is loaded as an add-in, so that its COM side is not loaded twice.
    fn is_loaded(&self, path: &Path) -> bool;
    /// Unload every add-in: the program ends.
    fn close(&self) -> Result<(), String>;
}

/// A program that loads no worksheet add-ins.
pub struct NoWorksheetAddins;

impl WorksheetAddins for NoWorksheetAddins {
    fn run(&self, name: &str, _: &[CalcValue]) -> Result<(CalcValue, bool), String> {
        Err(format!(
            "Cannot run the macro '{name}'. The macro may not be available in this workbook or all macros may be \
             disabled."
        ))
    }
    fn record_refusal(&self, _: &'static str) {}
    fn is_loaded(&self, _: &Path) -> bool {
        false
    }
    fn close(&self) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(feature = "xll")]
impl WorksheetAddins for calc_xll_host::XllHost {
    fn run(&self, name: &str, arguments: &[CalcValue]) -> Result<(CalcValue, bool), String> {
        self.run_variant(name, arguments)
    }
    fn record_refusal(&self, owner: &'static str) {
        let _ = self.with_workbook_context(|context| {
            Ok(context.refuse_by("COM object-model call refused", owner))
        });
    }
    fn is_loaded(&self, path: &Path) -> bool {
        self.contains_loaded_module(path)
    }
    fn close(&self) -> Result<(), String> {
        self.close()
    }
}

pub(crate) struct ApplicationServices {
    pub hwnd: usize,
    pub host: Rc<dyn WorksheetAddins>,
    pub events: Cell<bool>,
    /// The Book1 shell's worksheet name, set by the workbook harness (`Projection::set_sheet`).
    pub sheet: RefCell<Option<String>>,
}
impl ApplicationHost for ApplicationServices {
    fn hwnd(&self) -> isize {
        self.hwnd as isize
    }
    fn run(&self, name: &str, args: &[AutoValue]) -> Result<AutoValue, AutoError> {
        let mut end = args.len();
        while end > 0 && args[end - 1].is_missing() {
            end -= 1;
        }
        let args = args[..end]
            .iter()
            .map(values::to_calc)
            .collect::<Result<Vec<_>, _>>()?;
        let (value, integer) = self
            .host
            .run(name, &args)
            .map_err(|why| AutoError::excel(1004, why))?;
        if value.is_missing() {
            return Ok(AutoValue::Null);
        }
        let result = values::from_calc(&value, integer)?;
        // One row comes as a list, from 1 (Excel 16.0.20729).
        Ok(match result {
            AutoValue::Array(array) if matches!(array.shape, AutoArrayShape::Matrix { rows: 1, columns: 2.., .. }) => {
                AutoValue::Array(Box::new(AutoArray::vector(1, array.values)))
            }
            result => result,
        })
    }
    fn events_enabled(&self) -> bool {
        self.events.get()
    }
    fn set_events_enabled(&self, enabled: bool) {
        self.events.set(enabled);
    }
    fn record_refusal(&self, error: &AutoError) {
        let owner = match error {
            AutoError::NotModelled { owner, .. } => *owner,
            AutoError::Excel {
                number: 1004,
                description,
            } if description == "needs a workbook: open in DNA Calc" => "dc-0f1k",
            AutoError::Excel { number: 1004, .. } => "dc-17spk",
            _ => return,
        };
        self.host.record_refusal(owner);
    }
    fn shell_sheet(&self) -> Option<String> {
        self.sheet.borrow().clone()
    }
    fn path(&self) -> Result<String, AutoError> {
        std::env::current_exe()
            .map_err(|why| AutoError::excel(1004, why.to_string()))?
            .parent()
            .map(|path| path.to_string_lossy().into_owned())
            .ok_or_else(|| AutoError::excel(1004, "application executable has no directory"))
    }
}

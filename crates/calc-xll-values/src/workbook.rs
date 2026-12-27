use calc_value::{CalcValue, ReferenceLike, SheetId, fold_workbook_name};
use std::{cell::RefCell, collections::BTreeMap};

/// What `xlDnaPane` answers where no command of an add-in runs on a workbook that a page shows.
pub fn no_panes() -> (i32, String) {
    (crate::INVALID_FUNCTION, "an add-in's panes are there in its commands".into())
}

/// The names of an add-in's own (`xlfSetName`), which no workbook shows.
pub trait AddinNames {
    fn value(&self, name: &str) -> Option<CalcValue>;
    fn set(&self, name: &str, value: CalcValue);
}

/// Those names where an add-in's host keeps them, folded, and how it gets at them.
pub struct OwnNames<'a, S>(pub &'a RefCell<S>, pub fn(&mut S) -> &mut BTreeMap<String, CalcValue>);

impl<S> AddinNames for OwnNames<'_, S> {
    fn value(&self, name: &str) -> Option<CalcValue> {
        self.1(&mut self.0.borrow_mut()).get(&fold_workbook_name(name)).cloned()
    }
    fn set(&self, name: &str, value: CalcValue) {
        self.1(&mut self.0.borrow_mut()).insert(fold_workbook_name(name), value);
    }
}

/// The workbook an add-in's command works on while it runs. Its worksheet functions have none: they see what
/// their formula gives them.
pub trait MacroWorkbook {
    /// The sheet that a reference without one means.
    fn active_sheet(&self) -> Option<SheetId>;
    /// `[Book]Sheet`, as `xlSheetNm` spells it.
    fn sheet_name(&self, sheet: SheetId) -> Result<String, String>;
    /// The sheet of that name, which may be written as [`Self::sheet_name`] gives it.
    fn sheet_named(&self, name: &str) -> Option<SheetId>;
    /// The values the cells show, for `xlCoerce`.
    fn read(&self, reference: &ReferenceLike) -> Result<CalcValue, String>;
    /// `xlSet`: write a value into the cells, or clear them.
    fn set(&self, destination: &ReferenceLike, value: Option<&CalcValue>) -> Result<(), String>;
    /// One of Excel's own commands (`xlc...`). `Err` has the status that the add-in gets.
    fn command(&self, function: i32, operands: &[CalcValue]) -> Result<Option<CalcValue>, (i32, String)>;
    /// `xlAbort`: whether the person has pressed Esc since the command began. `keep` says that a later call hears of it too.
    fn interrupted(&self, keep: bool) -> bool {
        let _ = keep;
        false
    }
    /// `DIALOG.BOX`: show the dialog box that the table describes, and wait. Its lists are names that the add-in set, and
    /// one with several choices sets one.
    fn dialog(&self, table: &CalcValue, names: &dyn AddinNames) -> Result<CalcValue, (i32, String)> {
        let _ = (table, names);
        Err((crate::INVALID_FUNCTION, "dc-yovfx: DIALOG.BOX needs a program with a window that waits".into()))
    }
    /// `xlfActiveCell`, `xlfSelection` and the information functions (`xlfGetCell` and the others). `Err` has the status that the add-in gets.
    fn look(&self, function: i32, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)>;
    /// A worksheet function (`xlfSum`, `xlfNow`), which reads the cells its operands refer to.
    fn worksheet(&self, name: &str, operands: &[CalcValue]) -> Result<CalcValue, String> {
        crate::worksheet_value(name, operands)
    }
    /// `xlfEvaluate`: a reference or a name of the workbook, or the value of a formula.
    fn evaluate(&self, expression: &str) -> Result<CalcValue, String> {
        Err(format!("dc-snz.2: EVALUATE of {expression} has no workbook binding"))
    }
    /// `xlDnaObject`: one call on Excel's object model, as `calc_object_model::addin_calls` describes it.
    fn object(&self, operands: &[CalcValue]) -> CalcValue;
    /// `xlDnaPane`: show a form in a task pane, or take the next thing the person did in one. `Err` has the
    /// status that the add-in gets.
    fn pane(&self, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)>;
}

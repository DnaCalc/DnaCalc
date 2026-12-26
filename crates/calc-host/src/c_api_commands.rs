//! Excel C API `xlc*` commands as translations to object-model
//! members. A command is implemented once, here: it decodes its operands the way the XLM command
//! documents them, then calls the same described member Excel's object model has for the
//! operation (`Range.FormulaR1C1`, `Application.Calculate`, `Names.Add`, ...) on whatever
//! [`ObjectModel`] the host passes in. The command therefore does exactly what the member does:
//! a member the profile has not implemented answers its own typed refusal, and the command passes
//! it through unchanged, so a command starts working when its member lands.
//!
//! The caller is the in-process `Excel12` entry (dc-17spk.16) and `ExecuteExcel4Macro`
//! (dc-17spk.19); neither is in this crate. Operands are [`AutoValue`]s: an omitted operand is
//! [`AutoValue::Missing`], a reference operand is an [`AutoValue::Object`] range or the XLM text
//! form (`R2C3`, `R2C3:R4C5`, always R1C1).
//!
//! Sources: the Excel 4.0 Macro Functions Reference (arguments and codes), MS-XLSB Cetab (operand
//! counts), and docs/architecture/C_API_COMMANDS.md (ordinals). Most completed commands return
//! TRUE. The Windows C2 capture records the missing result of `RUN` of a VBA Sub. The remaining
//! return values and operand translations belong to dc-oxh8w.9.

use calc_fml::reference::{AxisRef, column_letters};
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectModel, ObjectRef, geometry,
};
use calc_value::{MAX_COLUMNS, MAX_ROWS};

/// Owner of every refusal this module raises for an unmeasured form.
const OWNER: &str = "dc-oxh8w.9";

/// One command: its ordinal (the callback number without the `xlCommand` bit), the SDK
/// symbol, the XLM name, the most operands it takes and the object-model member it translates to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XlcCommand {
    /// Ordinal in `XLCALL.H`; the callback number is this ORed with `0x8000`.
    pub ordinal: u16,
    /// SDK symbol, for example `xlcFormula`.
    pub symbol: &'static str,
    /// XLM name, for example `FORMULA`.
    pub xlm: &'static str,
    /// Maximum number of operands in the documented XLM signature.
    pub max_operands: usize,
    /// The member (or members) the command calls, as `Interface.Member`.
    pub member: &'static str,
}

const fn c(
    ordinal: u16,
    symbol: &'static str,
    xlm: &'static str,
    max_operands: usize,
    member: &'static str,
) -> XlcCommand {
    XlcCommand {
        ordinal,
        symbol,
        xlm,
        max_operands,
        member,
    }
}

/// The portable dispatcher commands, by ordinal.
pub const COMMANDS: &[XlcCommand] = &[
    c(4, "xlcSave", "SAVE", 0, "_Workbook.Save"),
    c(17, "xlcRun", "RUN", 2, "_Application.Run"),
    c(
        22,
        "xlcSetPrintArea",
        "SET.PRINT.AREA",
        1,
        "PageSetup.PrintArea",
    ),
    c(
        31,
        "xlcCalculateNow",
        "CALCULATE.NOW",
        0,
        "_Application.Calculate",
    ),
    c(
        42,
        "xlcFormatNumber",
        "FORMAT.NUMBER",
        1,
        "Range.NumberFormat",
    ),
    c(47, "xlcColumnWidth", "COLUMN.WIDTH", 5, "Range.ColumnWidth"),
    c(49, "xlcCut", "CUT", 2, "Range.Cut"),
    c(50, "xlcCopy", "COPY", 2, "Range.Copy"),
    c(51, "xlcPaste", "PASTE", 1, "_Worksheet.Paste"),
    c(52, "xlcClear", "CLEAR", 1, "Range.Clear"),
    c(
        53,
        "xlcPasteSpecial",
        "PASTE.SPECIAL",
        7,
        "Range.PasteSpecial",
    ),
    c(54, "xlcEditDelete", "EDIT.DELETE", 1, "Range.Delete"),
    c(55, "xlcInsert", "INSERT", 2, "Range.Insert"),
    c(61, "xlcDefineName", "DEFINE.NAME", 7, "Names.Add"),
    c(63, "xlcFormulaGoto", "FORMULA.GOTO", 2, "_Application.Goto"),
    c(95, "xlcWorkspace", "WORKSPACE", 16, "Window.DisplayVerticalScrollBar"),
    c(96, "xlcFormula", "FORMULA", 2, "Range.FormulaR1C1"),
    c(97, "xlcFormulaFill", "FORMULA.FILL", 2, "Range.FormulaR1C1"),
    c(98, "xlcFormulaArray", "FORMULA.ARRAY", 2, "Range.FormulaArray"),
    c(109, "xlcSelect", "SELECT", 2, "Range.Select"),
    c(110, "xlcDeleteName", "DELETE.NAME", 1, "Name.Delete"),
    c(119, "xlcNew", "NEW", 3, "Workbooks.Add"),
    c(120, "xlcCancelCopy", "CANCEL.COPY", 1, "_Application.CutCopyMode"),
    c(122, "xlcMessage", "MESSAGE", 2, "_Application.StatusBar"),
    c(127, "xlcRowHeight", "ROW.HEIGHT", 4, "Range.RowHeight"),
    c(132, "xlcSelectSpecial", "SELECT.SPECIAL", 3, "Range.SpecialCells"),
    c(141, "xlcEcho", "ECHO", 1, "_Application.ScreenUpdating"),
    c(144, "xlcFileClose", "FILE.CLOSE", 2, "_Workbook.Close"),
    c(
        167,
        "xlcCalculateDocument",
        "CALCULATE.DOCUMENT",
        0,
        "_Worksheet.Calculate",
    ),
    c(291, "xlcWorkbookSelect", "WORKBOOK.SELECT", 3, "Sheets.Select"),
    c(292, "xlcWorkbookActivate", "WORKBOOK.ACTIVATE", 2, "_Worksheet.Activate"),
    // An older name of OPTIONS.CALCULATION, whose first operands are the same.
    c(32, "xlcCalculation", "CALCULATION", 11, "_Application.Calculation"),
    c(318, "xlcOptionsCalculation", "OPTIONS.CALCULATION", 10, "_Application.Calculation"),
    c(354, "xlcWorkbookInsert", "WORKBOOK.INSERT", 1, "Sheets.Add"),
    c(
        386,
        "xlcWorkbookName",
        "WORKBOOK.NAME",
        2,
        "_Worksheet.Name",
    ),
];

/// The command with this ordinal, when the dispatcher serves it.
pub fn command(ordinal: u16) -> Option<&'static XlcCommand> {
    COMMANDS.iter().find(|command| command.ordinal == ordinal)
}

/// The command a callback number (`xlCommand | ordinal`) names; `None` when the command bit is
/// absent or the dispatcher does not serve the ordinal.
pub fn command_for_callback(callback: u32) -> Option<&'static XlcCommand> {
    if callback & 0xC000 != 0x8000 {
        return None;
    }
    command((callback & 0x3FFF) as u16)
}

/// The places of the operands that `command` takes as a reference and not as a value.
pub fn reference_operands(command: &XlcCommand) -> &'static [usize] {
    match command.xlm {
        "SELECT" | "COPY" | "CUT" => &[0, 1],
        "PASTE" | "FORMULA.GOTO" => &[0],
        "FORMULA" | "FORMULA.ARRAY" | "FORMULA.FILL" | "COLUMN.WIDTH" | "ROW.HEIGHT" | "DEFINE.NAME" => &[1],
        _ => &[],
    }
}

/// Why a command did not complete.
#[derive(Clone, Debug, PartialEq)]
pub enum XlcError {
    /// The dispatcher does not serve this ordinal (the caller's refusal names the owning bead).
    NotServed(u16),
    /// More operands than the command takes, or an operand of a type the command cannot read
    /// (Excel answers `xlretInvCount` / `xlretInvXloper`).
    Operand(&'static str),
    /// A form whose Excel behaviour is not measured yet; owned by the named bead.
    NotModelled {
        /// The unmeasured form.
        what: &'static str,
        /// Tracker ID owning it.
        owner: &'static str,
    },
    /// The member the command translates to failed: its own typed refusal or Excel error.
    Model(AutoError),
}

impl From<AutoError> for XlcError {
    fn from(error: AutoError) -> Self {
        XlcError::Model(error)
    }
}

type Done = Result<AutoValue, XlcError>;

/// Run the command `ordinal` with `operands` against `model` and return its result operand.
pub fn execute(model: &dyn ObjectModel, ordinal: u16, operands: &[AutoValue]) -> Done {
    let spec = command(ordinal).ok_or(XlcError::NotServed(ordinal))?;
    // Trailing omitted operands are as if absent; an omitted one before a given one stays.
    let mut operands = operands;
    while matches!(operands.last(), Some(AutoValue::Missing)) {
        operands = &operands[..operands.len() - 1];
    }
    if operands.len() > spec.max_operands {
        return Err(XlcError::Operand("too many operands"));
    }
    let run = Run { model, operands };
    let result = if ordinal == 17 {
        run.run_macro()
    } else {
        match ordinal {
            4 => run.save(),
            22 => run.set_print_area(),
            31 => run.calculate_now(),
            42 => run.format_number(),
            47 => run.column_width(),
            49 => run.copy_cut("Cut"),
            50 => run.copy_cut("Copy"),
            51 => run.paste(),
            52 => run.clear(),
            53 => run.paste_special(),
            54 => run.shift("Delete", [-4159, -4162]),
            55 => run.shift("Insert", [-4161, -4121]),
            61 => run.define_name(),
            63 => run.formula_goto(),
            95 => run.workspace(),
            96 => run.formula(false),
            97 => run.formula(true),
            98 => run.formula_array(),
            109 => run.select(),
            110 => run.delete_name(),
            119 => run.new_workbook(),
            120 => run.put(&run.application(), "CutCopyMode", AutoValue::Bool(false)),
            122 => run.message(),
            127 => run.row_height(),
            132 => run.select_special(),
            141 => run.echo(),
            144 => run.file_close(),
            167 => run.calculate_document(),
            291 => run.workbook_select(),
            292 => run.workbook_activate(),
            32 | 318 => run.options_calculation(),
            354 => run.workbook_insert(),
            386 => run.workbook_name(),
            _ => Err(XlcError::NotServed(ordinal)),
        }
        .map(|()| AutoValue::Bool(true))
    };
    if let Err(XlcError::Model(error @ AutoError::NotModelled { .. })) = &result {
        model.record_refusal(error);
    }
    result
}

struct Run<'a> {
    model: &'a dyn ObjectModel,
    operands: &'a [AutoValue],
}

fn refuse(what: &'static str) -> XlcError {
    XlcError::NotModelled { what, owner: OWNER }
}

impl Run<'_> {
    /// A documented optional form may still require a separate translation.
    fn require_supported_operands(&self, count: usize, what: &'static str) -> Result<(), XlcError> {
        if self.operands.len() > count {
            return Err(refuse(what));
        }
        Ok(())
    }

    fn operand(&self, index: usize) -> &AutoValue {
        self.operands.get(index).unwrap_or(&AutoValue::Missing)
    }

    /// Call a described member. `args` are the caller-supplied arguments in declared order; a put's
    /// assigned value is the last.
    fn call(
        &self,
        target: &ObjectRef,
        member: &str,
        kind: InvokeKind,
        args: Vec<AutoValue>,
    ) -> Done {
        let member = Descriptor::get()
            .member(target.interface, member, kind)
            .ok_or(XlcError::Operand("member is not described"))?;
        Ok(self.model.invoke(
            target,
            &Call {
                interface: target.interface,
                member,
                args,
                lcid: 0,
            },
        )?)
    }

    fn object(&self, target: &ObjectRef, member: &str) -> Result<ObjectRef, XlcError> {
        match self.call(target, member, InvokeKind::Get, vec![])? {
            AutoValue::Object(object) => Ok(object),
            _ => Err(XlcError::Operand("member did not answer an object")),
        }
    }

    fn application(&self) -> ObjectRef {
        self.model.application()
    }

    /// The reference operand at `index`: a range object, the XLM text form, or the selection when
    /// the operand is omitted.
    fn range(&self, index: usize) -> Result<ObjectRef, XlcError> {
        match self.operand(index) {
            AutoValue::Object(object) => Ok(object.clone()),
            AutoValue::Missing => self.object(&self.application(), "Selection"),
            AutoValue::Text(text) => {
                let a1 = r1c1_text_to_a1(&text.to_string_lossy(), || self.active_coordinates())?;
                match self.call(
                    &self.application(),
                    "Range",
                    InvokeKind::Get,
                    vec![AutoValue::text(&a1)],
                )? {
                    AutoValue::Object(object) => Ok(object),
                    _ => Err(XlcError::Operand("Range did not answer an object")),
                }
            }
            _ => Err(XlcError::Operand("reference operand")),
        }
    }

    /// An operand supplied as an object is borrowed; text and selection acquire a range.
    fn with_range_operand<T>(
        &self,
        index: usize,
        use_range: impl FnOnce(&ObjectRef) -> Result<T, XlcError>,
    ) -> Result<T, XlcError> {
        let range = self.range(index)?;
        let result = use_range(&range);
        if !matches!(self.operand(index), AutoValue::Object(_)) {
            self.model.released(&range);
        }
        result
    }

    fn active_coordinates(&self) -> Result<(u32, u32), XlcError> {
        let active = self.object(&self.application(), "ActiveCell")?;
        let coordinate = |member| match self.call(&active, member, InvokeKind::Get, vec![])? {
            AutoValue::I4(value) => u32::try_from(value).map_err(|_| INVALID_REFERENCE),
            _ => Err(INVALID_REFERENCE),
        };
        let position = (|| Ok((coordinate("Row")?, coordinate("Column")?)))();
        self.model.released(&active);
        position
    }

    fn put(&self, range: &ObjectRef, member: &str, value: AutoValue) -> Result<(), XlcError> {
        self.call(range, member, InvokeKind::Put, vec![value])
            .map(|_| ())
    }

    fn method(
        &self,
        target: &ObjectRef,
        member: &str,
        args: Vec<AutoValue>,
    ) -> Result<(), XlcError> {
        self.call(target, member, InvokeKind::Method, args)
            .map(|_| ())
    }

    fn number(&self, index: usize) -> Result<f64, XlcError> {
        match self.operand(index) {
            AutoValue::I2(v) => Ok(f64::from(*v)),
            AutoValue::I4(v) => Ok(f64::from(*v)),
            AutoValue::R4(v) => Ok(f64::from(*v)),
            AutoValue::R8(v) => Ok(*v),
            AutoValue::Bool(v) => Ok(f64::from(u8::from(*v))),
            _ => Err(XlcError::Operand("numeric operand")),
        }
    }

    fn text(&self, index: usize) -> Result<AutoValue, XlcError> {
        match self.operand(index) {
            value @ AutoValue::Text(_) => Ok(value.clone()),
            _ => Err(XlcError::Operand("text operand")),
        }
    }

    // CALCULATE.NOW (): the application's calculate.
    fn calculate_now(&self) -> Result<(), XlcError> {
        self.method(&self.application(), "Calculate", vec![])
    }

    // CALCULATE.DOCUMENT (): the active sheet.
    fn calculate_document(&self) -> Result<(), XlcError> {
        let sheet = self.object(&self.application(), "ActiveSheet")?;
        self.method(&sheet, "Calculate", vec![])
    }

    // NEW (type_num, xy_series, add_logical): 1 is a workbook of one worksheet, 5 an ordinary one, and a text its template.
    // An omitted type is a sheet of the kind that is in front.
    fn new_workbook(&self) -> Result<(), XlcError> {
        self.require_supported_operands(1, "NEW with a chart's operands")?;
        let template = match self.operand(0) {
            template @ AutoValue::Text(_) => template.clone(),
            AutoValue::Missing => AutoValue::I4(-4167),
            _ => match self.number(0)? {
                1.0 => AutoValue::I4(-4167), // xlWBATWorksheet
                5.0 => AutoValue::Missing,
                2.0 | 3.0 | 4.0 | 6.0 | 7.0 => return Err(refuse("NEW of a sheet that is no worksheet")),
                _ => return Err(AutoError::excel(1004, "Invalid sheet type").into()),
            },
        };
        let args = if template.is_missing() { vec![] } else { vec![template] };
        let books = self.object(&self.application(), "Workbooks")?;
        let made = self.call(&books, "Add", InvokeKind::Method, args);
        self.model.released(&books);
        if let AutoValue::Object(book) = made? {
            self.model.released(&book);
        }
        Ok(())
    }

    // FILE.CLOSE (save_logical, route_logical): the active workbook. Without the first operand Excel asks the person.
    fn file_close(&self) -> Result<(), XlcError> {
        self.require_supported_operands(1, "FILE.CLOSE with a routing slip")?;
        let book = self.object(&self.application(), "ActiveWorkbook")?;
        let save = match self.operand(0) {
            AutoValue::Missing => {
                let AutoValue::Bool(saved) = self.call(&book, "Saved", InvokeKind::Get, vec![])? else {
                    return Err(XlcError::Operand("Saved did not answer a Boolean"));
                };
                if !saved {
                    self.model.released(&book);
                    return Err(refuse("FILE.CLOSE that asks whether to save"));
                }
                false
            }
            _ => self.number(0)? != 0.0,
        };
        let closed = self.method(&book, "Close", vec![AutoValue::Bool(save)]);
        self.model.released(&book);
        closed
    }

    // SAVE (): the active workbook.
    fn save(&self) -> Result<(), XlcError> {
        let book = self.object(&self.application(), "ActiveWorkbook")?;
        self.method(&book, "Save", vec![])
    }

    // WORKSPACE (fixed, decimals, r1c1, scroll, ...): the scroll bars. An omitted operand keeps what is there.
    fn workspace(&self) -> Result<(), XlcError> {
        if (0..self.operands.len()).any(|index| index != 3 && !self.operand(index).is_missing()) {
            return Err(refuse("WORKSPACE with operands other than the scroll bars"));
        }
        if self.operand(3).is_missing() {
            return Ok(());
        }
        let on = geometry::boolean(self.operand(3)).map_err(|_| XlcError::Operand("logical operand"))?;
        let window = self.object(&self.application(), "ActiveWindow")?;
        let done = ["DisplayVerticalScrollBar", "DisplayHorizontalScrollBar"]
            .into_iter()
            .try_for_each(|bar| self.put(&window, bar, AutoValue::Bool(on)));
        self.model.released(&window);
        done
    }

    // ECHO (logical): screen updating. C2 measured an omitted operand toggling the current value.
    fn echo(&self) -> Result<(), XlcError> {
        let app = self.application();
        let on = if self.operand(0).is_missing() {
            let AutoValue::Bool(current) =
                self.call(&app, "ScreenUpdating", InvokeKind::Get, vec![])?
            else {
                return Err(XlcError::Operand("ScreenUpdating did not answer a Boolean"));
            };
            !current
        } else {
            geometry::boolean(self.operand(0)).map_err(|_| XlcError::Operand("logical operand"))?
        };
        self.put(&app, "ScreenUpdating", AutoValue::Bool(on))
    }

    // MESSAGE (logical, text): a number or logical shows the text in the status bar when it is
    // nonzero or TRUE; zero, FALSE and every other type restore it. Showing without text restores.
    fn message(&self) -> Result<(), XlcError> {
        let show = match self.operand(0) {
            AutoValue::Bool(v) => *v,
            AutoValue::I2(v) => *v != 0,
            AutoValue::I4(v) => *v != 0,
            AutoValue::R4(v) => *v != 0.,
            AutoValue::R8(v) => *v != 0.,
            _ => false,
        };
        let value = match (show, self.operand(1)) {
            (true, text @ AutoValue::Text(_)) => text.clone(),
            _ => AutoValue::Bool(false),
        };
        self.put(&self.application(), "StatusBar", value)
    }

    // RUN (macro_text): the named procedure. A reference to a macro-sheet cell and the step
    // argument are XLM macro-sheet control flow, not a procedure call.
    fn run_macro(&self) -> Done {
        // The optional step is logical. C2 recorded xlErrValue for the numeric
        // argument 601, with the named VBA procedure left uncalled.
        if let [AutoValue::Text(_), AutoValue::R8(step)] = self.operands
            && step.is_finite()
            && !matches!(*step, 0.0 | 1.0)
        {
            return Ok(AutoValue::Error(2015)); // xlErrValue in CVErr form
        }
        self.require_supported_operands(1, "RUN with a second operand")?;
        match self.operand(0) {
            AutoValue::Text(_) => {
                let name = self.text(0)?;
                self.call(&self.application(), "Run", InvokeKind::Method, vec![name])
                    .map(|value| match value {
                        // A VBA Sub completed without a value in the ww17 C2 capture.
                        AutoValue::Empty | AutoValue::Missing => AutoValue::Missing,
                        _ => AutoValue::Bool(true),
                    })
            }
            AutoValue::Object(_) => Err(refuse("RUN of a macro-sheet reference")),
            _ => Err(XlcError::Operand("macro operand")),
        }
    }

    // FORMULA enters text in the active cell or the first cell of an explicit range (C2).
    // FORMULA.FILL enters the relative formula in every cell of the range or selection.
    fn formula(&self, fill: bool) -> Result<(), XlcError> {
        let text = match self.operand(0) {
            AutoValue::Missing => return Err(XlcError::Operand("formula text")),
            value @ (AutoValue::Text(_)
            | AutoValue::R8(_)
            | AutoValue::I4(_)
            | AutoValue::I2(_)
            | AutoValue::Bool(_)) => value.clone(),
            _ => return Err(XlcError::Operand("formula text")),
        };
        if !fill && self.operand(1).is_missing() {
            let active = self.object(&self.application(), "ActiveCell")?;
            let result = self.put(&active, "FormulaR1C1", text);
            self.model.released(&active);
            return result;
        }
        self.with_range_operand(1, |range| {
            if fill {
                return self.put(range, "FormulaR1C1", text);
            }
            let count = self.call(range, "Count", InvokeKind::Get, vec![])?;
            if matches!(count, AutoValue::I4(1) | AutoValue::R8(1.0)) {
                return self.put(range, "FormulaR1C1", text);
            }
            let first = self.call(
                range,
                "Item",
                InvokeKind::Get,
                vec![AutoValue::I4(1), AutoValue::I4(1)],
            )?;
            let AutoValue::Object(first) = first else {
                return Err(XlcError::Operand("Range.Item did not answer a range"));
            };
            let result = self.put(&first, "FormulaR1C1", text);
            self.model.released(&first);
            result
        })
    }

    // CLEAR on a worksheet defaults to clearing its contents (type 3); ww18 truncates finite
    // fractional codes toward zero and fails with xlretFailed on out-of-range codes.
    fn clear(&self) -> Result<(), XlcError> {
        let member = if self.operand(0).is_missing() {
            "ClearContents"
        } else {
            let code = self.number(0)?;
            if !code.is_finite() {
                return Err(XlcError::Operand("type_num"));
            }
            match code.trunc() {
                1.0 => "Clear",
                2.0 => "ClearFormats",
                3.0 => "ClearContents",
                4.0 => "ClearComments",
                _ => {
                    return Err(
                        AutoError::excel(1004, "Clear method of Range class failed").into(),
                    );
                }
            }
        };
        let selection = self.object(&self.application(), "Selection")?;
        let result = self.method(&selection, member, vec![]);
        self.model.released(&selection);
        result
    }

    // SELECT (selection, [active_cell]): selects `selection` on the active sheet, and when
    // `active_cell` is supplied inside `selection`, activates that cell within the selection.
    fn select(&self) -> Result<(), XlcError> {
        if self.operand(0).is_missing() {
            return Err(refuse("SELECT without a selection"));
        }
        // Excel 16.0.20729 answers 32, as for a selection that it cannot make.
        if matches!(self.operand(0), AutoValue::Error(_)) {
            return Err(AutoError::excel(1004, "Select method of Range class failed").into());
        }
        for index in [0, 1] {
            if self
                .operand(index)
                .as_text()
                .is_some_and(|text| is_three_d_r1c1_text(&text))
            {
                return Err(AutoError::excel(1004, "Select method of Range class failed").into());
            }
        }
        if self.operand(1).is_missing() {
            return self.with_range_operand(0, |range| self.method(range, "Select", vec![]));
        }
        check_select_active_operand(self.operand(0), self.operand(1))?;
        self.with_range_operand(1, |active| {
            self.with_range_operand(0, |selection| {
                let app = self.application();
                let active_sheet = self.object(&app, "ActiveSheet")?;
                let selection_sheet = self.object(selection, "Worksheet")?;
                let on_active = selection_sheet.key == active_sheet.key;
                self.model.released(&active_sheet);
                if !on_active {
                    self.model.released(&selection_sheet);
                    return Err(
                        AutoError::excel(1004, "Select method of Range class failed").into(),
                    );
                }
                let active_cell_sheet = self.object(active, "Worksheet")?;
                let same_sheet = active_cell_sheet.key == selection_sheet.key;
                self.model.released(&active_cell_sheet);
                self.model.released(&selection_sheet);
                if !same_sheet {
                    return Err(
                        AutoError::excel(1004, "Activate method of Range class failed").into(),
                    );
                }
                let count = self.call(active, "Count", InvokeKind::Get, vec![])?;
                if !matches!(count, AutoValue::I4(1) | AutoValue::R8(1.0)) {
                    return Err(refuse("SELECT with a multi-cell active-cell operand"));
                }
                let int_prop = |target: &ObjectRef, name: &str| -> Result<i64, XlcError> {
                    match self.call(target, name, InvokeKind::Get, vec![])? {
                        AutoValue::I4(v) => Ok(i64::from(v)),
                        AutoValue::R8(v) => Ok(v as i64),
                        _ => Err(INVALID_REFERENCE),
                    }
                };
                let sel_row = int_prop(selection, "Row")?;
                let sel_col = int_prop(selection, "Column")?;
                let rows_obj = self.object(selection, "Rows")?;
                let sel_rows = int_prop(&rows_obj, "Count");
                self.model.released(&rows_obj);
                let sel_rows = sel_rows?;
                let cols_obj = self.object(selection, "Columns")?;
                let sel_cols = int_prop(&cols_obj, "Count");
                self.model.released(&cols_obj);
                let sel_cols = sel_cols?;
                let act_row = int_prop(active, "Row")?;
                let act_col = int_prop(active, "Column")?;
                if !(sel_row..sel_row + sel_rows).contains(&act_row)
                    || !(sel_col..sel_col + sel_cols).contains(&act_col)
                {
                    return Err(active_cell_outside());
                }
                self.method(selection, "Select", vec![])?;
                self.method(active, "Activate", vec![])
            })
        })
    }

    // FORMAT.NUMBER (format_text) on the selection.
    fn format_number(&self) -> Result<(), XlcError> {
        if self.operand(0).is_missing() {
            return Ok(());
        }
        let format = self.text(0)?;
        self.on_selection(|selection| self.put(selection, "NumberFormat", format))
    }

    fn on_selection<T>(&self, act: impl FnOnce(&ObjectRef) -> Result<T, XlcError>) -> Result<T, XlcError> {
        let selection = self.object(&self.application(), "Selection")?;
        let result = act(&selection);
        self.model.released(&selection);
        result
    }

    // COLUMN.WIDTH (width_num, reference, standard, type_num, standard_num): characters, as `Range.ColumnWidth`.
    fn column_width(&self) -> Result<(), XlcError> {
        self.require_supported_operands(4, "COLUMN.WIDTH with a new standard width")?;
        self.size("ColumnWidth", "UseStandardWidth", "EntireColumn")
    }

    // ROW.HEIGHT (height_num, reference, standard_height, type_num): points, as `Range.RowHeight`.
    fn row_height(&self) -> Result<(), XlcError> {
        self.size("RowHeight", "UseStandardHeight", "EntireRow")
    }

    // The type hides (1), shows (2) or fits (3) the whole columns or rows. Then come the standard size and the size itself,
    // the order of Microsoft's reference. Excel 16.0.20729 was asked for each alone.
    fn size(&self, member: &str, standard: &str, whole: &str) -> Result<(), XlcError> {
        let given = [0, 2, 3].map(|index| !self.operand(index).is_missing());
        if given.iter().filter(|given| **given).count() > 1 {
            return Err(refuse("a size together with a standard size or a type"));
        }
        self.with_range_operand(1, |range| match given {
            [_, _, true] => {
                let kind = self.number(3)?;
                let lines = self.object(range, whole)?;
                let result = match kind {
                    1.0 => self.put(&lines, "Hidden", AutoValue::Bool(true)),
                    2.0 => self.put(&lines, "Hidden", AutoValue::Bool(false)),
                    3.0 => self.method(&lines, "AutoFit", vec![]),
                    _ => Err(refuse("a type of size other than 1, 2 and 3")),
                };
                self.model.released(&lines);
                result
            }
            [_, true, _] if matches!(self.operand(2), AutoValue::Bool(true)) => {
                self.put(range, standard, AutoValue::Bool(true))
            }
            [_, true, _] => Err(refuse("a standard size that is not TRUE")),
            [true, ..] => self.put(range, member, AutoValue::R8(self.number(0)?)),
            _ => Err(refuse("a size without a number")),
        })
    }

    // INSERT / EDIT.DELETE (shift_num) on the selection: 1 shift cells right/left, 2 down/up,
    // 3 the entire rows, 4 the entire columns. `codes` are the XlInsertShiftDirection or
    // XlDeleteShiftDirection constants for 1 and 2.
    fn shift(&self, member: &str, codes: [i32; 2]) -> Result<(), XlcError> {
        self.require_supported_operands(1, "INSERT with a second operand")?;
        let shift = if self.operand(0).is_missing() {
            None
        } else {
            let raw = self.number(0)?;
            if !raw.is_finite() {
                return Err(XlcError::Operand("shift_num"));
            }
            let shift = raw.trunc();
            if !matches!(shift, 1.0 | 2.0 | 3.0 | 4.0) {
                return Err(
                    AutoError::excel(1004, format!("{member} method of Range class failed")).into(),
                );
            }
            Some(shift)
        };
        if member == "Insert"
            && !matches!(
                self.call(&self.application(), "CutCopyMode", InvokeKind::Get, vec![])?,
                AutoValue::Bool(false) | AutoValue::I2(0) | AutoValue::I4(0)
            )
        {
            return Err(refuse("INSERT with a pending cut or copy"));
        }
        let selection = self.object(&self.application(), "Selection")?;
        let result = match shift {
            None => self.method(&selection, member, vec![]),
            Some(1.0) => self.method(&selection, member, vec![AutoValue::I4(codes[0])]),
            Some(2.0) => self.method(&selection, member, vec![AutoValue::I4(codes[1])]),
            Some(3.0) => {
                let rows = self.object(&selection, "EntireRow")?;
                let r = self.method(&rows, member, vec![]);
                self.model.released(&rows);
                r
            }
            Some(4.0) => {
                let columns = self.object(&selection, "EntireColumn")?;
                let r = self.method(&columns, member, vec![]);
                self.model.released(&columns);
                r
            }
            Some(_) => unreachable!("shift_num was checked"),
        };
        self.model.released(&selection);
        result
    }

    // COPY (from_reference, to_reference) and CUT: to the clipboard, or at once to the target.
    fn copy_cut(&self, member: &str) -> Result<(), XlcError> {
        let from = self.range(0)?;
        let args = if self.operand(1).is_missing() {
            vec![]
        } else {
            vec![AutoValue::Object(self.range(1)?)]
        };
        self.method(&from, member, args)
    }

    // PASTE (to_reference): the clipboard into the reference, or at the selection, of the active sheet.
    fn paste(&self) -> Result<(), XlcError> {
        let sheet = self.object(&self.application(), "ActiveSheet")?;
        let args = if self.operand(0).is_missing() {
            vec![]
        } else {
            vec![AutoValue::Object(self.range(0)?)]
        };
        self.method(&sheet, "Paste", args)
    }

    // Worksheet PASTE.SPECIAL translates XLM dialog ordinals to VBA enumeration values.
    fn paste_special(&self) -> Result<(), XlcError> {
        self.require_supported_operands(4, "PASTE.SPECIAL chart or external clipboard form")?;
        if matches!(self.operand(0), AutoValue::Missing | AutoValue::Text(_)) {
            return Err(refuse("PASTE.SPECIAL without a worksheet paste code"));
        }
        let paste = match self.number(0)? {
            1.0 => -4104, // xlPasteAll
            2.0 => -4123, // xlPasteFormulas
            3.0 => -4163, // xlPasteValues
            4.0 => -4122, // xlPasteFormats
            5.0 => -4144, // xlPasteComments
            6.0 => 7,     // xlPasteAllExceptBorders
            _ => return Err(XlcError::Operand("paste_num")),
        };
        let operation = if self.operand(1).is_missing() {
            AutoValue::Missing
        } else {
            AutoValue::I4(match self.number(1)? {
                1.0 => -4142, // xlPasteSpecialOperationNone
                2.0 => 2,     // xlPasteSpecialOperationAdd
                3.0 => 3,     // xlPasteSpecialOperationSubtract
                4.0 => 4,     // xlPasteSpecialOperationMultiply
                5.0 => 5,     // xlPasteSpecialOperationDivide
                _ => return Err(XlcError::Operand("operation_num")),
            })
        };
        let flag = |index| match self.operand(index) {
            AutoValue::Missing => Ok(AutoValue::Missing),
            value => geometry::boolean(value)
                .map(AutoValue::Bool)
                .map_err(|_| XlcError::Operand("logical operand")),
        };
        let args = vec![AutoValue::I4(paste), operation, flag(2)?, flag(3)?];
        let selection = self.object(&self.application(), "Selection")?;
        let result = self.method(&selection, "PasteSpecial", args);
        self.model.released(&selection);
        result
    }

    // WORKBOOK.INSERT inserts a worksheet before the active worksheet.
    fn workbook_insert(&self) -> Result<(), XlcError> {
        match self.operand(0) {
            AutoValue::Missing => {}
            AutoValue::Text(_) => return Err(refuse("WORKBOOK.INSERT using a template")),
            _ => match self.number(0)? {
                1.0 => {}
                2.0 | 3.0 | 4.0 | 6.0 | 7.0 => {
                    return Err(refuse("WORKBOOK.INSERT of a non-worksheet sheet"));
                }
                _ => return Err(AutoError::excel(1004, "Invalid sheet type").into()),
            },
        }
        let sheets = self.object(&self.application(), "Sheets")?;
        let result = self.call(&sheets, "Add", InvokeKind::Method, vec![]);
        self.model.released(&sheets);
        if let AutoValue::Object(sheet) = result? {
            self.model.released(&sheet);
        }
        Ok(())
    }

    // SET.PRINT.AREA sets the active worksheet's area, or clears it with empty text.
    fn set_print_area(&self) -> Result<(), XlcError> {
        if self.operand(0).is_missing() {
            return Err(
                AutoError::excel(1004, "SET.PRINT.AREA requires a range or empty text").into(),
            );
        }
        let sheet = self.object(&self.application(), "ActiveSheet")?;
        let result = (|| {
            let address = if matches!(self.operand(0), AutoValue::Text(text) if text.utf16_code_units().is_empty())
            {
                AutoValue::text("")
            } else {
                self.with_range_operand(0, |range| {
                    let owner = self.object(range, "Worksheet")?;
                    let same_sheet = owner.key == sheet.key;
                    self.model.released(&owner);
                    if !same_sheet {
                        return Err(refuse("SET.PRINT.AREA with a reference on another sheet"));
                    }
                    self.call(range, "Address", InvokeKind::Get, vec![])
                })?
            };
            let page = self.object(&sheet, "PageSetup")?;
            let result = self.put(&page, "PrintArea", address);
            self.model.released(&page);
            result
        })();
        self.model.released(&sheet);
        result
    }

    // WORKBOOK.NAME (oldname_text, [newname_text]) renames a sheet in the active workbook.
    // With newname_text omitted (ww18), an existing sheet is left unchanged and TRUE is returned.
    fn workbook_name(&self) -> Result<(), XlcError> {
        let old = self.text(0)?;
        let new = if self.operand(1).is_missing() {
            None
        } else {
            Some(self.text(1)?)
        };
        let sheets = self.object(&self.application(), "Sheets")?;
        let item = self.call(&sheets, "Item", InvokeKind::Get, vec![old]);
        self.model.released(&sheets);
        let AutoValue::Object(sheet) = item? else {
            return Err(XlcError::Operand("Sheets.Item did not answer an object"));
        };
        let result = match new {
            Some(new) => self.put(&sheet, "Name", new),
            None => Ok(()),
        };
        self.model.released(&sheet);
        result
    }

    // DEFINE.NAME (name_text, refers_to): refers_to is formula text in R1C1.
    fn define_name(&self) -> Result<(), XlcError> {
        self.require_supported_operands(2, "DEFINE.NAME with additional name options")?;
        let name = self.text(0)?;
        let refers_to = match self.operand(1) {
            AutoValue::Missing => return Err(refuse("DEFINE.NAME without refers_to")),
            value @ (AutoValue::Text(_) | AutoValue::R8(_) | AutoValue::Bool(_)) => value.clone(),
            _ => return Err(refuse("DEFINE.NAME with a reference object or an array")),
        };
        let names = self.object(&self.application(), "Names")?;
        let add = Descriptor::get()
            .member(names.interface, "Add", InvokeKind::Method)
            .ok_or(XlcError::Operand("member is not described"))?;
        let position = |wanted: &str| {
            add.arguments()
                .position(|param| param.name.as_deref() == Some(wanted))
                .ok_or(XlcError::Operand("member is not described"))
        };
        let (name_at, refers_at) = (position("Name")?, position("RefersToR1C1")?);
        let mut args = vec![AutoValue::Missing; refers_at.max(name_at) + 1];
        args[name_at] = name;
        args[refers_at] = refers_to;
        self.method(&names, "Add", args)
    }

    // DELETE.NAME (name_text). Excel 16.0.20729 answers TRUE for a name that does not exist too.
    fn delete_name(&self) -> Result<(), XlcError> {
        let name = self.text(0)?;
        let names = self.object(&self.application(), "Names")?;
        let found = self.call(&names, "Item", InvokeKind::Method, vec![name]);
        self.model.released(&names);
        let item = match found {
            Ok(AutoValue::Object(item)) => item,
            Ok(_) => return Err(XlcError::Operand("Names.Item did not answer an object")),
            Err(XlcError::Model(AutoError::Excel { .. })) => return Ok(()),
            Err(why) => return Err(why),
        };
        let result = self.method(&item, "Delete", vec![]);
        self.model.released(&item);
        result
    }

    // FORMULA.GOTO (reference, corner): the reference may be on another sheet, which then comes to the front.
    fn formula_goto(&self) -> Result<(), XlcError> {
        // Excel goes back to where the last FORMULA.GOTO came from.
        if self.operand(0).is_missing() {
            return Err(refuse("FORMULA.GOTO without a reference"));
        }
        let mut args = vec![match self.operand(0) {
            value @ (AutoValue::Object(_) | AutoValue::Text(_)) => value.clone(),
            _ => return Err(XlcError::Operand("reference operand")),
        }];
        if !self.operand(1).is_missing() {
            args.push(AutoValue::Bool(self.logical(1)?));
        }
        self.method(&self.application(), "Goto", args)
    }

    fn logical(&self, index: usize) -> Result<bool, XlcError> {
        geometry::boolean(self.operand(index)).map_err(|_| XlcError::Operand("logical operand"))
    }

    // FORMULA.ARRAY (formula_text, reference): one array formula over the reference or the selection. The text is R1C1,
    // relative to the first cell. A cell of an array stands for the whole array (Excel 16.0.20729).
    fn formula_array(&self) -> Result<(), XlcError> {
        let text = self.text(0)?;
        if !text.as_text().is_some_and(|text| text.starts_with('=')) {
            return Err(refuse("FORMULA.ARRAY with a text that is not a formula"));
        }
        self.with_range_operand(1, |range| {
            let count = self.call(range, "Count", InvokeKind::Get, vec![])?;
            let whole = matches!(count, AutoValue::I4(1) | AutoValue::R8(1.0))
                .then(|| self.object(range, "CurrentArray").ok()).flatten();
            let target = whole.as_ref().unwrap_or(range);
            let result = (|| {
                let first = vec![AutoValue::I4(1), AutoValue::I4(1)];
                let AutoValue::Object(first) = self.call(target, "Item", InvokeKind::Get, first)? else {
                    return Err(XlcError::Operand("Range.Item did not answer a range"));
                };
                // xlR1C1 to xlA1, the only notation of Range.FormulaArray here.
                let told = vec![text, AutoValue::I4(-4150), AutoValue::I4(1), AutoValue::Missing, AutoValue::Object(first.clone())];
                let formula = self.call(&self.application(), "ConvertFormula", InvokeKind::Method, told);
                self.model.released(&first);
                self.put(target, "FormulaArray", formula?)
            })();
            if let Some(whole) = whole {
                self.model.released(&whole);
            }
            result
        })
    }

    // SELECT.SPECIAL (type_num, value_type, levels), the choices of the dialog Go To Special.
    fn select_special(&self) -> Result<(), XlcError> {
        let kind = self.number(0)?;
        let all = match self.operand(2) {
            AutoValue::Missing => false,
            _ => match self.number(2)? {
                1.0 => false,
                2.0 => true,
                _ => return Err(refuse("SELECT.SPECIAL with levels other than 1 and 2")),
            },
        };
        self.on_selection(|selection| {
            let special = |what: i32| (InvokeKind::Method, "SpecialCells", vec![AutoValue::I4(what)]);
            let (invoke, member, mut args) = match kind {
                1.0 => special(-4144),
                2.0 => special(2),
                3.0 => special(-4123),
                4.0 => special(4),
                5.0 => (InvokeKind::Get, "CurrentRegion", vec![]),
                6.0 => (InvokeKind::Get, "CurrentArray", vec![]),
                7.0 | 8.0 => {
                    let member = if kind == 7.0 { "RowDifferences" } else { "ColumnDifferences" };
                    let active = self.object(&self.application(), "ActiveCell")?;
                    (InvokeKind::Method, member, vec![AutoValue::Object(active)])
                }
                9.0 => (InvokeKind::Get, if all { "Precedents" } else { "DirectPrecedents" }, vec![]),
                10.0 => (InvokeKind::Get, if all { "Dependents" } else { "DirectDependents" }, vec![]),
                11.0 => special(11),
                12.0 => special(12),
                0.0 => return Err(AutoError::excel(1004, "SELECT.SPECIAL method failed").into()),
                _ => return Err(refuse("SELECT.SPECIAL of objects and of formats")),
            };
            if matches!(kind, 2.0 | 3.0) && !self.operand(1).is_missing() {
                args.push(AutoValue::I4(self.number(1)? as i32));
            }
            let AutoValue::Object(found) = self.call(selection, member, invoke, args)? else {
                return Err(XlcError::Operand("the member did not answer a range"));
            };
            let result = self.method(&found, "Select", vec![]);
            self.model.released(&found);
            result
        })
    }

    // OPTIONS.CALCULATION (type_num, iter, max_num, max_change, ...): 1 automatic, 2 except tables, 3 manual. In Excel
    // 16.0.20729 the type 0 changed nothing, and 4 gave manual.
    fn options_calculation(&self) -> Result<(), XlcError> {
        self.require_supported_operands(4, "OPTIONS.CALCULATION with more than the iteration")?;
        let app = self.application();
        let mode = match self.operand(0) {
            AutoValue::Missing => None,
            _ => match self.number(0)?.trunc() {
                0.0 => None,
                1.0 => Some(-4105),
                2.0 => Some(2),
                3.0 | 4.0 => Some(-4135),
                _ => return Err(refuse("OPTIONS.CALCULATION with a type outside 0 to 4")),
            },
        };
        let iterate = match self.operand(1) {
            AutoValue::Missing => None,
            _ => Some(AutoValue::Bool(self.logical(1)?)),
        };
        let number = |index| match self.operand(index) {
            AutoValue::Missing => Ok(None),
            _ => self.number(index).map(|value| Some(AutoValue::R8(value))),
        };
        let settings = [
            ("Iteration", iterate),
            ("MaxIterations", number(2)?),
            ("MaxChange", number(3)?),
            ("Calculation", mode.map(AutoValue::I4)),
        ];
        for (member, value) in settings {
            if let Some(value) = value {
                self.put(&app, member, value)?;
            }
        }
        Ok(())
    }

    // WORKBOOK.SELECT (name_array, active_name, replace): one sheet or several of the active workbook.
    fn workbook_select(&self) -> Result<(), XlcError> {
        let sheets = self.object(&self.application(), "Sheets")?;
        let result = (|| {
            let sheet = |name: AutoValue| match self.call(&sheets, "Item", InvokeKind::Get, vec![name])? {
                AutoValue::Object(sheet) => Ok(sheet),
                _ => Err(XlcError::Operand("Sheets.Item did not answer an object")),
            };
            let names = match self.operand(0) {
                AutoValue::Missing => return Err(AutoError::excel(1004, "WORKBOOK.SELECT method failed").into()),
                AutoValue::Array(names) => {
                    let mut names = names.clone();
                    for name in &mut names.values {
                        *name = self.own_sheet(name)?;
                    }
                    AutoValue::Array(names)
                }
                name => self.own_sheet(name)?,
            };
            let chosen = sheet(names)?;
            let replace = if self.operand(2).is_missing() { vec![] } else { vec![AutoValue::Bool(self.logical(2)?)] };
            let result = self.method(&chosen, "Select", replace);
            self.model.released(&chosen);
            result?;
            if self.operand(1).is_missing() {
                return Ok(());
            }
            let front = sheet(self.own_sheet(self.operand(1))?)?;
            let result = self.method(&front, "Activate", vec![]);
            self.model.released(&front);
            result
        })();
        self.model.released(&sheets);
        result
    }

    // WORKBOOK.ACTIVATE (sheet_name, new_window_logical).
    fn workbook_activate(&self) -> Result<(), XlcError> {
        self.require_supported_operands(1, "WORKBOOK.ACTIVATE in a new window")?;
        let sheets = self.object(&self.application(), "Sheets")?;
        let found = self.own_sheet(self.operand(0)).and_then(|name| self.call(&sheets, "Item", InvokeKind::Get, vec![name]));
        self.model.released(&sheets);
        let AutoValue::Object(sheet) = found? else {
            return Err(XlcError::Operand("Sheets.Item did not answer an object"));
        };
        let result = self.method(&sheet, "Activate", vec![]);
        self.model.released(&sheet);
        result
    }

    /// The name of a sheet of the active workbook, which an add-in may write as `[Book]Sheet`.
    fn own_sheet(&self, name: &AutoValue) -> Result<AutoValue, XlcError> {
        let text = name.as_text().ok_or(XlcError::Operand("sheet name"))?;
        let Some((book, sheet)) = text.strip_prefix('[').and_then(|rest| rest.split_once(']')) else {
            return Ok(name.clone());
        };
        let active = self.object(&self.application(), "ActiveWorkbook")?;
        let own = self.call(&active, "Name", InvokeKind::Get, vec![]);
        self.model.released(&active);
        if own?.as_text().is_some_and(|own| own.to_lowercase() == book.to_lowercase()) {
            return Ok(AutoValue::text(sheet));
        }
        Err(refuse("WORKBOOK.SELECT of a sheet in another workbook"))
    }
}

/// SELECT whose active cell is not in the selection: Excel 16.0.20729 fails with status 32 and selects nothing.
fn active_cell_outside() -> XlcError {
    AutoError::excel(1004, "Select method of Range class failed").into()
}

const INVALID_REFERENCE: XlcError = XlcError::Operand("text reference");

fn valid_sheet_qualifier(qualifier: &str) -> bool {
    match qualifier
        .strip_prefix('\'')
        .and_then(|q| q.strip_suffix('\''))
    {
        Some(sheet) => !sheet.is_empty() && !sheet.replace("''", "").contains('\''),
        None => {
            !qualifier.is_empty()
                && qualifier
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
        }
    }
}

/// True when `text` is a 3-D R1C1 sheet-range reference (`Sheet1:Sheet2!R1C1`,
/// `Sheet1:'O''Brien ! data'!R1C1`, or `'Sheet 1:Sheet 2'!R1C1`) with no `[workbook]` prefix.
fn is_three_d_r1c1_text(text: &str) -> bool {
    let Some((qualifier, body)) = text.rsplit_once('!') else {
        return false;
    };
    if qualifier.contains(['[', ']']) {
        return false;
    }
    let (first, last) = body.split_once(':').unwrap_or((body, body));
    let (Some(first), Some(last)) = (r1c1_endpoint(first), r1c1_endpoint(last)) else {
        return false;
    };
    if first.0.is_some() != last.0.is_some() || first.1.is_some() != last.1.is_some() {
        return false;
    }
    let mut in_quotes = false;
    let mut split_at = None;
    let bytes = qualifier.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() {
        match bytes[idx] {
            b'\'' if in_quotes && bytes.get(idx + 1) == Some(&b'\'') => idx += 1,
            b'\'' => in_quotes = !in_quotes,
            b':' if !in_quotes => {
                if split_at.replace(idx).is_some() {
                    return false;
                }
            }
            _ => {}
        }
        idx += 1;
    }
    if let Some(colon) = split_at {
        return valid_sheet_qualifier(&qualifier[..colon])
            && valid_sheet_qualifier(&qualifier[colon + 1..]);
    }
    qualifier
        .strip_prefix('\'')
        .and_then(|q| q.strip_suffix('\''))
        .is_some_and(|inner| {
            !inner.replace("''", "").contains('\'')
                && inner
                    .split_once(':')
                    .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
        })
}

/// Precheck `SELECT`'s second operand before any member call so invalid syntax or an absolute
/// active cell outside an absolute selection fails before touching `ObjectModel`.
fn check_select_active_operand(selection: &AutoValue, active: &AutoValue) -> Result<(), XlcError> {
    match active {
        AutoValue::Object(_) => return Ok(()),
        AutoValue::Text(active_text) => {
            let active_str = active_text.to_string_lossy();
            let (_, active_body) = active_str.rsplit_once('!').unwrap_or(("", &active_str));
            if let Some((qualifier, _)) = active_str.rsplit_once('!') {
                if qualifier.contains(['[', ']', ':']) {
                    return Err(refuse("a workbook-qualified or 3-D text reference"));
                }
                if !valid_sheet_qualifier(qualifier) {
                    return Err(INVALID_REFERENCE);
                }
            }
            let (act_first, act_last) = active_body
                .split_once(':')
                .unwrap_or((active_body, active_body));
            let act_first = r1c1_endpoint(act_first).ok_or(INVALID_REFERENCE)?;
            let act_last = r1c1_endpoint(act_last).ok_or(INVALID_REFERENCE)?;
            if act_first != act_last || act_first.0.is_none() || act_first.1.is_none() {
                return Err(refuse("SELECT with a multi-cell active-cell operand"));
            }
            if let (Some(AxisRef::Absolute(ar)), Some(AxisRef::Absolute(ac))) = act_first
                && let AutoValue::Text(sel_text) = selection
            {
                let sel_str = sel_text.to_string_lossy();
                let (_, sel_body) = sel_str.rsplit_once('!').unwrap_or(("", &sel_str));
                let (sel_first, sel_last) = sel_body.split_once(':').unwrap_or((sel_body, sel_body));
                if let (Some(sf), Some(sl)) = (r1c1_endpoint(sel_first), r1c1_endpoint(sel_last)) {
                    let row_ok = match (sf.0, sl.0) {
                        (None, None) => Some(true),
                        (Some(AxisRef::Absolute(r1)), Some(AxisRef::Absolute(r2))) => {
                            Some((r1.min(r2)..=r1.max(r2)).contains(&ar))
                        }
                        _ => None,
                    };
                    let col_ok = match (sf.1, sl.1) {
                        (None, None) => Some(true),
                        (Some(AxisRef::Absolute(c1)), Some(AxisRef::Absolute(c2))) => {
                            Some((c1.min(c2)..=c1.max(c2)).contains(&ac))
                        }
                        _ => None,
                    };
                    if matches!(row_ok, Some(false)) || matches!(col_ok, Some(false)) {
                        return Err(active_cell_outside());
                    }
                }
            }
            Ok(())
        }
        _ => Err(XlcError::Operand("reference operand")),
    }
}

/// Each endpoint has a row, a column, or both. An empty coordinate after R or C is relative zero.
fn r1c1_endpoint(text: &str) -> Option<(Option<AxisRef>, Option<AxisRef>)> {
    fn axis(text: &str, limit: u32) -> Option<AxisRef> {
        if text.is_empty() {
            return Some(AxisRef::Relative(0));
        }
        if let Some(offset) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            let offset = offset.parse::<i32>().ok()?;
            return (offset.unsigned_abs() < limit).then_some(AxisRef::Relative(offset));
        }
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let index = text.parse().ok()?;
        (1..=limit)
            .contains(&index)
            .then_some(AxisRef::Absolute(index))
    }

    if let Some(row) = text.strip_prefix(['R', 'r']) {
        if let Some((row, column)) = row.split_once(['C', 'c']) {
            Some((Some(axis(row, MAX_ROWS)?), Some(axis(column, MAX_COLUMNS)?)))
        } else {
            Some((Some(axis(row, MAX_ROWS)?), None))
        }
    } else {
        Some((
            None,
            Some(axis(text.strip_prefix(['C', 'c'])?, MAX_COLUMNS)?),
        ))
    }
}

/// Translate a single sheet's R1C1 area to Application.Range's A1 spelling.
pub(crate) fn r1c1_text_to_a1(
    text: &str,
    active: impl FnOnce() -> Result<(u32, u32), XlcError>,
) -> Result<String, XlcError> {
    let (qualifier, body) = match text.rsplit_once('!') {
        None => ("", text),
        Some((qualifier, body)) => {
            if qualifier.contains(['[', ']', ':']) {
                return Err(refuse("a workbook-qualified or 3-D text reference"));
            }
            let quoted = qualifier
                .strip_prefix('\'')
                .and_then(|q| q.strip_suffix('\''));
            let valid = match quoted {
                Some(sheet) => !sheet.is_empty() && !sheet.replace("''", "").contains('\''),
                None => {
                    !qualifier.is_empty()
                        && qualifier
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
                }
            };
            if !valid {
                return Err(INVALID_REFERENCE);
            }
            (&text[..text.len() - body.len()], body)
        }
    };
    let (first, last) = body.split_once(':').unwrap_or((body, body));
    let first = r1c1_endpoint(first).ok_or(INVALID_REFERENCE)?;
    let last = r1c1_endpoint(last).ok_or(INVALID_REFERENCE)?;
    if first.0.is_some() != last.0.is_some() || first.1.is_some() != last.1.is_some() {
        return Err(INVALID_REFERENCE);
    }
    let (row, column) = if [first.0, first.1, last.0, last.1]
        .into_iter()
        .any(|axis| matches!(axis, Some(AxisRef::Relative(_))))
    {
        active()?
    } else {
        (1, 1)
    };
    let place = |axis: AxisRef, origin, limit| {
        u32::try_from(axis.at(origin))
            .ok()
            .filter(|n| (1..=limit).contains(n))
            .ok_or(INVALID_REFERENCE)
    };
    let cell = |(r, c): (Option<AxisRef>, Option<AxisRef>)| {
        let row = r.map(|axis| place(axis, row, MAX_ROWS)).transpose()?;
        let column = c.map(|axis| place(axis, column, MAX_COLUMNS)).transpose()?;
        Ok::<_, XlcError>(format!(
            "{}{}",
            column.map(column_letters).unwrap_or_default(),
            row.map(|row| row.to_string()).unwrap_or_default(),
        ))
    };
    let a1 = cell(first)?;
    if first == last && first.0.is_some() && first.1.is_some() {
        Ok(format!("{qualifier}{a1}"))
    } else {
        Ok(format!("{qualifier}{a1}:{}", cell(last)?))
    }
}

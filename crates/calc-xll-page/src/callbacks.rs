//! The answers to an add-in's `Excel12` calls. The statuses and result operands are the ones measured on
//! Excel 16.0.20527 that the native host's `callbacks.rs` documents.

use crate::function::invoke;
use crate::host::{Addin, Registration, State};
use crate::wire::{In, Operand, Out};
use calc_func::{ReferenceRead, UserFunctionContext};
use calc_value::{CalcValue, CellKey, CoreRef, ExcelText, SheetId, WorksheetErrorCode, fold_workbook_name};
use calc_xll_values::*;
use std::cell::Cell;
use std::rc::Rc;

/// The tracker entry of a refusal, from the text that names it.
pub(crate) fn owner(why: &str) -> Option<&'static str> {
    ["dc-snz.23", "dc-snz.2", "dc-17spk.17"]
        .into_iter()
        .find(|owner| why.strip_prefix(owner).is_some_and(|rest| rest.starts_with(':')))
}

/// One entry into the add-in, while it runs.
pub(crate) struct Frame<'a> {
    addin: Rc<Addin>,
    /// The function or command entered; `None` in xlAutoOpen and xlAutoClose.
    registration: Option<Rc<Registration>>,
    context: Option<&'a mut dyn UserFunctionContext>,
    /// What a command works on. A function has none, also one that a command's own change calculates.
    workbook: Option<&'a dyn MacroWorkbook>,
    /// The add-in has been told that a cell it read is not calculated yet.
    pub uncalced: bool,
}

/// What a call answers, before it becomes bytes.
struct Reply {
    status: i32,
    write: Write,
}

enum Write {
    /// The result operand is left alone.
    Nothing,
    Value(CalcValue),
    Integer(i32),
    /// A cell of the calling sheet.
    Cell(CellKey),
    Sheet(SheetId),
    Error(i32),
}

type Failure = (i32, String);

impl Reply {
    fn status(status: i32) -> Self {
        let failed = matches!(status, INVALID_FUNCTION | FAILED | NOT_THREAD_SAFE);
        Self { status, write: if failed { Write::Error(15) } else { Write::Nothing } }
    }
    fn uncalced() -> Self {
        Self { status: UNCALCED, write: Write::Error(15) }
    }
}

impl From<Write> for Reply {
    fn from(write: Write) -> Self {
        Self { status: SUCCESS, write }
    }
}

fn failed(why: impl Into<String>) -> Failure {
    (FAILED, why.into())
}

fn text(value: &CalcValue) -> Result<String, Failure> {
    match value.core_ref() {
        CoreRef::Text(text) => {
            String::from_utf16(text.utf16_code_units()).map_err(|_| failed("invalid UTF-16 callback text"))
        }
        _ => Err(failed("callback requires text")),
    }
}

fn worded(text: &str) -> Write {
    Write::Value(CalcValue::text(ExcelText::from_interop_assignment(text)))
}

/// A yes or no argument: a logical, or a number that is not zero.
fn is_set(value: &CalcValue) -> bool {
    value.as_logical().unwrap_or_else(|| value.as_number().is_some_and(|number| number != 0.))
}

impl<'a> Frame<'a> {
    pub fn lifecycle(addin: &Rc<Addin>) -> Self {
        Self { addin: addin.clone(), registration: None, context: None, workbook: None, uncalced: false }
    }

    pub fn entry(
        addin: &Rc<Addin>,
        registration: &Rc<Registration>,
        context: Option<&'a mut dyn UserFunctionContext>,
    ) -> Self {
        Self { addin: addin.clone(), registration: Some(registration.clone()), context, workbook: None, uncalced: false }
    }

    pub fn command(addin: &Rc<Addin>, registration: &Rc<Registration>, workbook: &'a dyn MacroWorkbook) -> Self {
        Self { workbook: Some(workbook), ..Self::entry(addin, registration, None) }
    }

    /// Answer one call, from its bytes to its bytes.
    pub fn serve(&mut self, call: &[u8]) -> Vec<u8> {
        let reply = match self.answer(call) {
            Ok(reply) => reply,
            Err((status, why)) => {
                self.refuse(&why);
                Reply::status(status)
            }
        };
        let mut out = Out::default();
        out.i32(reply.status);
        let start = out.0.len();
        out.u8(1);
        let written = match reply.write {
            Write::Nothing => {
                out.0.truncate(start);
                out.u8(0);
                Ok(())
            }
            Write::Value(value) => out.value(&value, &mut self.addin.state.borrow_mut().sheets),
            Write::Integer(number) => {
                out.integer(number);
                Ok(())
            }
            Write::Cell(cell) => {
                out.local(cell, cell);
                Ok(())
            }
            Write::Sheet(sheet) => {
                out.sheet(self.addin.state.borrow_mut().sheets.encode(sheet));
                Ok(())
            }
            Write::Error(code) => {
                out.error(code);
                Ok(())
            }
        };
        if let Err(why) = written {
            self.refuse(&why);
            out.0.clear();
            out.i32(FAILED);
            out.u8(1);
            out.error(15);
        }
        out.0
    }

    /// A capability the host lacks: the calling formula shows it, whatever the add-in makes of the status.
    fn refuse(&mut self, why: &str) {
        match &mut self.context {
            Some(context) => {
                context.refuse_by("an XLL callback is not modelled", owner(why).unwrap_or("dc-snz.2"));
            }
            None => self.addin.state.borrow_mut().refusals.push(why.into()),
        }
    }

    fn here(&self) -> Option<SheetId> {
        match self.workbook {
            Some(workbook) => workbook.active_sheet(),
            None => self.context.as_ref().and_then(|context| context.caller()).map(|cell| cell.sheet()),
        }
    }

    /// A worksheet function's own signature; a command and the lifecycle exports have none.
    fn signature(&self) -> Option<&XllSignature> {
        self.registration.as_ref().filter(|registration| registration.macro_type != 2).map(|registration| &registration.signature)
    }

    fn answer(&mut self, call: &[u8]) -> Result<Reply, Failure> {
        let mut call = In(call);
        let function = call.i32().map_err(failed)?;
        let wanted = call.u8().map_err(failed)? != 0;
        let count = call.u32().map_err(failed)?;
        let here = self.here();
        let operands = {
            let state = self.addin.state.borrow();
            (0..count).map(|_| call.operand(&state.sheets, here)).collect::<Result<Vec<_>, _>>().map_err(failed)?
        };
        if self.uncalced {
            // After status 64 an add-in may only free and return.
            return Ok(Reply { status: UNCALCED, write: Write::Nothing });
        }
        if let Some(status) = self.denied(function) {
            return Ok(Reply::status(status));
        }
        if too_many_arguments(function, operands.len()) {
            return Ok(Reply { status: INVALID_COUNT, write: Write::Error(15) });
        }
        if may_lead_nowhere(function)
            && let Some(values) = operands.iter().map(|own| own.value.clone().ok()).collect::<Option<Vec<_>>>()
            && let Some(answer) = leads_nowhere(function, &values, self.signature(), self.workbook.is_some(), |_| true)
        {
            return Ok(match answer {
                Ok(_) if !wanted => Write::Nothing.into(),
                Ok(value) => Write::Value(value).into(),
                Err(status) => Reply { status, write: Write::Error(15) },
            });
        }
        match function {
            XL_SHEET_ID => return self.sheet_id(&operands),
            XL_SHEET_NM => return self.sheet_name(&operands),
            _ => {}
        }
        let values: Vec<CalcValue> =
            operands.into_iter().map(|operand| operand.value).collect::<Result<_, _>>().map_err(failed)?;
        let reply = match function {
            XL_COERCE => self.coerce(&values)?,
            _ => self.run(function, &values)?,
        };
        Ok(if wanted { reply } else { Reply { write: Write::Nothing, ..reply } })
    }

    /// The calls Excel itself does not serve from this kind of function: they are its answers, not refusals.
    fn denied(&self, function: i32) -> Option<i32> {
        if function == XL_GET_INST {
            return Some(FAILED);
        }
        let XllSignature { macro_equivalent, thread_safe, .. } = *self.signature()?;
        match function {
            XLF_VOLATILE | XLF_SET_NAME if !macro_equivalent => Some(INVALID_FUNCTION),
            f if is_information(f) && !macro_equivalent => Some(INVALID_FUNCTION),
            XLF_EVALUATE if thread_safe => Some(NOT_THREAD_SAFE),
            f if f & XL_COMMAND != 0 && thread_safe => Some(NOT_THREAD_SAFE),
            f if f & XL_COMMAND != 0 && !macro_equivalent => Some(INVALID_FUNCTION),
            XL_UDF if thread_safe => Some(FAILED),
            _ => None,
        }
    }

    fn sheet_id(&mut self, operands: &[Operand]) -> Result<Reply, Failure> {
        let here = self.here();
        let sheet = match operands {
            [] => here,
            [Operand { kind: XL_SREF, .. }] => here,
            [Operand { kind: XL_REF, sheet, .. }] => *sheet,
            [Operand { kind: XL_STR, value: Ok(name), .. }] => {
                let name = text(name)?;
                if let Some(workbook) = self.workbook {
                    return Ok(workbook.sheet_named(&name).map_or(Reply::status(FAILED), |sheet| Write::Sheet(sheet).into()));
                }
                let wanted = fold_workbook_name(&name);
                let Some(sheet) = here else { return Ok(Reply::status(FAILED)) };
                let full = self.full_name(sheet)?;
                let bare = full.split_once(']').map_or(full.as_str(), |(_, sheet)| sheet);
                if wanted != fold_workbook_name(&full) && wanted != fold_workbook_name(bare) {
                    return Err(failed("dc-snz.2: xlSheetId of another sheet by its name is not modelled in a page"));
                }
                Some(sheet)
            }
            [_] => return Ok(Reply::status(INVALID_OPER)),
            _ => return Ok(Reply::status(INVALID_COUNT)),
        };
        Ok(sheet.map_or(Reply::status(FAILED), |sheet| Write::Sheet(sheet).into()))
    }

    fn sheet_name(&mut self, operands: &[Operand]) -> Result<Reply, Failure> {
        let sheet = match operands {
            [Operand { kind: XL_SREF, .. }] => self.here(),
            [Operand { kind: XL_REF, sheet, .. }] => *sheet,
            [_] => return Ok(Reply::status(INVALID_OPER)),
            _ => return Ok(Reply::status(INVALID_COUNT)),
        };
        match sheet {
            Some(sheet) if self.context.is_some() || self.workbook.is_some() => Ok(worded(&self.full_name(sheet)?).into()),
            _ => Ok(Reply::status(FAILED)),
        }
    }

    /// `[Book]Sheet`, as `xlSheetNm` spells it: a qualifier without the quotes a formula needs.
    fn full_name(&mut self, sheet: SheetId) -> Result<String, Failure> {
        if let Some(workbook) = self.workbook {
            return workbook.sheet_name(sheet).map_err(failed);
        }
        let context = self.context.as_mut().ok_or_else(|| failed("a sheet's name needs a calling formula"))?;
        let qualifier = context.reference_qualifier(sheet).map_err(failed)?;
        Ok(match qualifier.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\'')) {
            Some(quoted) => quoted.replace("''", "'"),
            None => qualifier,
        })
    }

    fn coerce(&mut self, values: &[CalcValue]) -> Result<Reply, Failure> {
        let (value, mask) = match values {
            [value] => (value, None),
            [value, mask] => {
                let mask = mask.as_number().filter(|n| *n >= 0. && n.fract() == 0. && *n <= f64::from(u16::MAX));
                (value, Some(mask.ok_or_else(|| {
                    failed("dc-snz.2: xlCoerce with a non-numeric type operand is not modelled")
                })? as u32))
            }
            _ => return Err((INVALID_COUNT, "xlCoerce expects one or two arguments".into())),
        };
        const VALUES: u32 = XL_NUM | XL_STR | XL_BOOL | XL_REF | XL_ERR | XL_MULTI | XL_INT;
        if mask.is_some_and(|mask| mask & !VALUES != 0) {
            return Err(failed("dc-snz.2: xlCoerce to Missing, Nil, SRef or flow types is not modelled"));
        }
        let mut value = value.clone();
        if let Some(reference) = value.as_reference() {
            if mask.is_some_and(|mask| mask & XL_REF != 0) {
                return Ok(Write::Value(value).into());
            }
            value = if reference.areas().len() > 1 {
                CalcValue::error(WorksheetErrorCode::Value)
            } else {
                match (self.workbook, self.context.as_mut()) {
                    (Some(workbook), _) => workbook.read(reference).map_err(failed)?,
                    (None, Some(context)) => match context.read_reference(reference).map_err(failed)? {
                        ReferenceRead::Value(value) => value,
                        ReferenceRead::Pending => {
                            self.uncalced = true;
                            return Ok(Reply::uncalced());
                        }
                    },
                    (None, None) => return Err(failed("dc-snz.2: xlCoerce reference outside formula")),
                }
            };
        }
        let Some(mask) = mask else {
            return Ok(Write::Value(value).into());
        };
        match coerce_mask(value, mask) {
            Ok((value, true)) => Ok(Write::Integer(value.as_number().unwrap_or(0.) as i32).into()),
            Ok((value, false)) => Ok(Write::Value(value).into()),
            Err(Coerced::Failed(code)) => Ok(Reply { status: FAILED, write: Write::Error(code) }),
            Err(Coerced::NotModelled(why)) => Err(failed(why)),
        }
    }

    fn run(&mut self, function: i32, values: &[CalcValue]) -> Result<Reply, Failure> {
        let require = |count: usize| {
            if values.len() == count {
                Ok(())
            } else {
                Err((INVALID_COUNT, format!("callback {function}: expected {count} arguments")))
            }
        };
        let logical = |yes| Ok(Write::Value(CalcValue::logical(yes)).into());
        match function {
            XL_GET_NAME => {
                require(0)?;
                Ok(worded(&self.addin.file).into())
            }
            XL_ABORT if values.len() <= 1 => logical(false),
            XL_RUNNING_ON_CLUSTER => {
                require(0)?;
                logical(false)
            }
            XL_GET_HWND => {
                require(0)?;
                Ok(Write::Integer(0).into())
            }
            XLF_CALLER => {
                require(0)?;
                Ok(match self.context.as_ref().and_then(|context| context.caller()) {
                    Some(cell) => Write::Cell(cell),
                    None => Write::Value(CalcValue::error(WorksheetErrorCode::Ref)),
                }
                .into())
            }
            // GET.BAR is answered with the add-in's own menus, below.
            f if is_information(f) && !(is_menu_function(f) && (self.workbook.is_some() || self.registration.is_none())) => {
                let addin = Rc::clone(&self.addin);
                let context = self.context.as_mut().map(|context| &mut **context as &mut dyn UserFunctionContext);
                let answer = information(f, values, self.workbook, context, || {
                    let state = addin.state.borrow();
                    let live = state.registrations.values().filter(|own| own.is_live());
                    live.map(|own| [addin.file.clone(), own.procedure.clone(), own.type_text.clone()]).collect()
                })?;
                Ok(Write::Value(answer).into())
            }
            XLF_VOLATILE => {
                if values.len() > 1 {
                    return Err((INVALID_COUNT, "VOLATILE expects zero or one argument".into()));
                }
                if let Some(context) = &mut self.context {
                    context.set_volatile(values.first().is_none_or(is_set));
                }
                logical(true)
            }
            XLF_REGISTER => self.register(values),
            XLF_UNREGISTER => {
                require(1)?;
                if self.signature().is_some_and(|signature| signature.thread_safe) {
                    return Err((NOT_THREAD_SAFE, "UNREGISTER from a thread-safe function".into()));
                }
                let id = values[0].as_number().ok_or_else(|| failed("UNREGISTER requires a register ID"))? as u64;
                Ok(match self.addin.state.borrow().registrations.get(&id) {
                    Some(registration) if registration.is_live() => {
                        registration.uses.set(registration.uses.get() - 1);
                        Write::Value(CalcValue::logical(true))
                    }
                    _ => Write::Value(CalcValue::error(WorksheetErrorCode::Value)),
                }
                .into())
            }
            XLF_SET_NAME => {
                if !(1..=2).contains(&values.len()) {
                    return Err((INVALID_COUNT, "SET.NAME expects one or two arguments".into()));
                }
                let name = fold_workbook_name(&text(&values[0])?);
                let state = &mut *self.addin.state.borrow_mut();
                state.names.remove(&name);
                state.defined.remove(&name);
                if let Some(value) = values.get(1).filter(|value| !value.is_missing()) {
                    // The register ID of a function makes the name that function's.
                    let function = value.as_number().map(|id| id as u64).filter(|id| state.registrations.contains_key(id));
                    match function {
                        Some(id) => drop(state.names.insert(name, id)),
                        None => drop(state.defined.insert(name, value.clone())),
                    }
                }
                logical(true)
            }
            XLF_EVALUATE => {
                require(1)?;
                let expression = text(&values[0])?;
                let name = fold_workbook_name(&expression);
                let (registered, defined) = {
                    let state = self.addin.state.borrow();
                    (state.names.get(&name).copied(), state.defined.get(&name).cloned())
                };
                let value = match (registered.map(|id| CalcValue::number(id as f64)).or(defined), self.context.as_mut()) {
                    (Some(value), _) => value,
                    (None, Some(context)) => {
                        context.evaluate_constant_expression(&expression, "dc-snz.2").map_err(failed)?
                    }
                    (None, None) => {
                        return Err(failed("dc-snz.2: EVALUATE expression requires an owning formula invocation"));
                    }
                };
                Ok(Write::Value(value).into())
            }
            XL_UDF => self.udf(values),
            XL_SET => {
                let workbook = self.workbook.ok_or((INVALID_FUNCTION, "dc-17spk.17: xlSet is for a command".into()))?;
                if !(1..=2).contains(&values.len()) {
                    return Err((INVALID_COUNT, "xlSet expects a destination and optional value".into()));
                }
                let Some(destination) = values[0].as_reference() else {
                    return Err((INVALID_OPER, "xlSet requires a reference destination".into()));
                };
                workbook.set(destination, values.get(1)).map_err(failed)?;
                logical(true)
            }
            XLF_ACTIVE_CELL | XLF_SELECTION if self.workbook.is_some() => {
                Ok(Write::Value(self.workbook.expect("it was just seen").look(function, values)?).into())
            }
            XL_DNA_OBJECT => {
                let workbook = self.workbook.ok_or_else(|| {
                    (INVALID_FUNCTION, "dc-4oxcr: an add-in's object model is there in its macros".into())
                })?;
                Ok(Write::Value(workbook.object(values)).into())
            }
            XL_DNA_PANE => Ok(Write::Value(self.workbook.ok_or_else(no_panes)?.pane(values)?).into()),
            // An add-in's worksheet functions change nothing of the program.
            ribbon if (ribbon == XL_DNA_RIBBON || is_menu_function(ribbon)) && (self.workbook.is_some() || self.registration.is_none()) => {
                let own = &mut self.addin.state.borrow_mut().ribbon;
                let answer = if ribbon == XL_DNA_RIBBON { own.call(values)? } else { own.menu(ribbon, values)? };
                Ok(Write::Value(answer).into())
            }
            XLF_DIALOG_BOX if self.workbook.is_some() => {
                require(1)?;
                let workbook = self.workbook.expect("it was just seen");
                let answer = workbook.dialog(&values[0], &OwnNames(&self.addin.state, |state| &mut state.defined))?;
                Ok(Write::Value(answer).into())
            }
            // A page has no status bar for an add-in's progress. The add-in is told so, and nobody else needs it.
            XLC_MESSAGE => Ok(Reply::status(INVALID_FUNCTION)),
            f if f & XL_COMMAND != 0 && self.workbook.is_some() => {
                let workbook = self.workbook.expect("it was just seen");
                Ok(workbook.command(f, values)?.map_or(Reply::status(SUCCESS), |value| Write::Value(value).into()))
            }
            f if f & XL_COMMAND != 0 => {
                Err((INVALID_FUNCTION, format!("dc-17spk.17: the command {f:#x} is not available in a page")))
            }
            XLF_CALL | XLF_REGISTER_ID | XLF_RTD | XLF_REFTEXT => {
                Err((INVALID_FUNCTION, format!("dc-snz.2: C API callback {function} is not available in a page")))
            }
            other => {
                let name = worksheet_name(other)
                    .ok_or_else(|| (INVALID_FUNCTION, format!("dc-snz.2: unsupported C API callback {other}")))?;
                let value = match (self.context.as_mut(), self.workbook) {
                    (Some(context), _) => context.worksheet_function_for(name, values, "dc-snz.2"),
                    (None, Some(workbook)) => workbook.worksheet(name, values),
                    (None, None) => worksheet_value(name, values),
                };
                Ok(Write::Value(value.map_err(failed)?).into())
            }
        }
    }

    /// `xlUDF`: one of the add-in's own functions, called by its register id or its name.
    fn udf(&mut self, values: &[CalcValue]) -> Result<Reply, Failure> {
        let Some((target, arguments)) = values.split_first() else {
            return Err((INVALID_COUNT, "xlUDF requires an ID or name".into()));
        };
        let registration = {
            let state = self.addin.state.borrow();
            let id = match target.as_number() {
                Some(id) => Some(id as u64),
                None => state.names.get(&fold_workbook_name(&text(target)?)).copied(),
            };
            id.and_then(|id| state.registrations.get(&id).cloned())
        };
        let Some(registration) = registration.filter(|registration| registration.is_live()) else {
            return Ok(Write::Value(CalcValue::error(WorksheetErrorCode::Name)).into());
        };
        if let Some(signature) = self.signature() {
            if registration.macro_type == 2 {
                return Err((
                    INVALID_FUNCTION,
                    "dc-snz.2: worksheet functions cannot invoke registered commands".into(),
                ));
            }
            if signature.macro_equivalent != registration.signature.macro_equivalent {
                return Err((
                    INVALID_FUNCTION,
                    "dc-snz.2: nested registered calls that change cached-read mode are not modelled".into(),
                ));
            }
        }
        let result = match &mut self.context {
            Some(context) => invoke(&self.addin, &registration, arguments, Some(&mut **context)),
            None => invoke(&self.addin, &registration, arguments, None),
        };
        match result {
            Ok(value) => Ok(Write::Value(value).into()),
            Err(why) if why == UNCALCED_RETURN => {
                self.uncalced = true;
                Ok(Reply::uncalced())
            }
            Err(why) => Err(failed(why)),
        }
    }

    fn register(&mut self, values: &[CalcValue]) -> Result<Reply, Failure> {
        if values.len() < 4 {
            return Err((INVALID_COUNT, "xlfRegister requires four arguments".into()));
        }
        if self.signature().is_some() {
            return Err((INVALID_FUNCTION, "dc-snz.2: registration from a worksheet function".into()));
        }
        let refused = || Ok(Write::Value(CalcValue::error(WorksheetErrorCode::Value)).into());
        if text(&values[0])? != self.addin.file {
            return Err(failed("dc-snz.2: a page's add-in can register its own functions only"));
        }
        if values[1].as_number().is_some() {
            // An export's ordinal. WebAssembly exports have names alone.
            return refused();
        }
        let procedure = text(&values[1])?;
        if !self.addin.exports(&procedure).map_err(failed)? {
            return Err(failed(format!("the add-in does not export {procedure}")));
        }
        let type_text = text(&values[2])?;
        let name = text(&values[3])?;
        let macro_type = values.get(5).and_then(CalcValue::as_number).unwrap_or(1.) as i32;
        // An empty type string is a command that returns a Boolean, as Excel-DNA registers its own.
        let types = if type_text.is_empty() && macro_type == 2 { "A" } else { &type_text };
        let signature = XllSignature::parse(types).map_err(failed)?;
        if !matches!(macro_type, 0..=2) || (macro_type == 2 && signature.thread_safe) {
            return refused();
        }
        let mut state = self.addin.state.borrow_mut();
        let State { registrations, names, .. } = &mut *state;
        let same = registrations.values().find(|registration| {
            registration.procedure == procedure
                && registration.type_text == type_text
                && registration.name == name
                && registration.macro_type == macro_type
        });
        let id = match same {
            Some(registration) => {
                registration.uses.set(registration.uses.get().saturating_add(1));
                registration.id
            }
            None => {
                let id = new_register_id();
                let registration = Registration {
                    id,
                    name: name.clone(),
                    procedure,
                    type_text,
                    signature,
                    macro_type,
                    docs: registration_docs(values),
                    uses: Cell::new(1),
                };
                registrations.insert(id, Rc::new(registration));
                id
            }
        };
        names.insert(fold_workbook_name(&name), id);
        Ok(Write::Value(CalcValue::number(id as f64)).into())
    }
}

/// A register ID that no other function of this program has: a formula finds the function by it alone, whichever add-in
/// it belongs to.
fn new_register_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

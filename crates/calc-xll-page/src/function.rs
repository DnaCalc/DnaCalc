use crate::callbacks::Frame;
use crate::host::{Addin, Registration};
use crate::wire::{In, Out};
use calc_func::{
    ReferenceRead, UserFunction, UserFunctionContext, UserFunctionInvocation, UserFunctionStep, UserInvocationFrame,
    UserReevaluationReason, new_async_request,
};
use calc_value::{CalcValue, CoreRef, WorksheetErrorCode};
use calc_xll_values::*;
use std::fmt;
use std::rc::Rc;

/// A registered function of an add-in in a page.
pub(crate) struct PageFunction {
    pub addin: Rc<Addin>,
    pub registration: Rc<Registration>,
}

impl fmt::Debug for PageFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PageFunction({} in {})", self.registration.name, self.addin.file)
    }
}

/// The type codes `guest.js` calls the procedure with, the result's first.
pub(crate) fn codes(signature: &XllSignature) -> Result<Vec<&'static str>, String> {
    use XllType::*;
    let code = |kind: &XllType| {
        Ok(match kind {
            Double => "B",
            Boolean => "A",
            UShort => "H",
            Short => "I",
            Int => "J",
            DoublePointer => "E",
            BooleanPointer => "L",
            ShortPointer => "M",
            IntPointer => "N",
            WideString => "C%",
            WideCountedString => "D%",
            WideStringInPlace => "F%",
            WideCountedStringInPlace => "G%",
            Fp12 => "K%",
            Oper12 => "Q",
            Oper12Reference => "U",
            AsyncHandle => "X",
            // A command may return nothing; a function that does is an asynchronous one.
            Void if signature.asynchronous || signature.arguments.is_empty() => ">",
            // The Excel 4 types (`xloper`, narrow text and FP) and what native code changes in place.
            kind => return Err(format!("dc-snz.2: its type {kind:?} is not supported in a page")),
        })
    };
    if matches!(signature.result, WideStringInPlace | WideCountedStringInPlace) {
        return Err("dc-snz.2: results in an argument's place are not supported in a page".into());
    }
    std::iter::once(&signature.result).chain(&signature.arguments).map(code).collect()
}

impl PageFunction {
    fn invoke(
        &self,
        arguments: &[CalcValue],
        context: Option<&mut dyn UserFunctionContext>,
    ) -> Result<CalcValue, String> {
        invoke(&self.addin, &self.registration, arguments, context)
    }
}

/// Call a registered function and wait for its value.
pub(crate) fn invoke(
    addin: &Rc<Addin>,
    registration: &Rc<Registration>,
    arguments: &[CalcValue],
    context: Option<&mut dyn UserFunctionContext>,
) -> Result<CalcValue, String> {
    match enter(addin, registration, arguments, context, None)? {
        Entered::Value(value) => Ok(value),
        Entered::Waiting => unreachable!("only a call with a request waits"),
    }
}

/// Run a registered command, which takes no arguments and whose result means nothing to anyone.
pub(crate) fn run(
    addin: &Rc<Addin>,
    registration: &Rc<Registration>,
    workbook: &dyn MacroWorkbook,
) -> Result<(), String> {
    if addin.state.borrow().closed {
        return Err("The add-in has ended.".into());
    }
    let codes = codes(&registration.signature)?;
    if codes.len() != 1 {
        return Err("dc-snz.2: a command with arguments is not supported in a page".into());
    }
    let mut request = Out::default();
    request.u8(2);
    request.name(&registration.procedure);
    request.u32(1);
    request.name(codes[0]);
    let before = addin.state.borrow().refusals.len();
    let mut frame = Frame::command(addin, registration, workbook);
    let ran = addin.request(&request, &mut |call| frame.serve(call));
    // What the host could not do for it, said once with this run.
    let refused = addin.state.borrow_mut().refusals.split_off(before);
    match (ran, refused.into_iter().next()) {
        (Err(why), _) | (Ok(_), Some(why)) => Err(why),
        (Ok(_), None) => Ok(()),
    }
}

enum Entered {
    Value(CalcValue),
    /// The add-in answers with `xlAsyncReturn`.
    Waiting,
}

/// Enter a registered function: the native host's order of preparing arguments, entering and reading back.
/// `awaited` is the number an asynchronous function hands to `xlAsyncReturn`.
fn enter(
    addin: &Rc<Addin>,
    registration: &Rc<Registration>,
    arguments: &[CalcValue],
    mut context: Option<&mut dyn UserFunctionContext>,
    awaited: Option<u64>,
) -> Result<Entered, String> {
    let failed = |error| Ok(Entered::Value(CalcValue::error(error)));
    let _reading = reading_with(context.as_ref().and_then(|context| context.environment()));
    let signature = &registration.signature;
    if !registration.is_live() || addin.state.borrow().closed {
        return failed(WorksheetErrorCode::Name);
    }
    if signature.asynchronous != awaited.is_some() {
        return Err("dc-snz.23: an asynchronous function needs a calculation that can wait for it".into());
    }
    if signature.volatile
        && let Some(context) = &mut context
    {
        context.set_volatile(true);
    }
    let codes = codes(signature)?;
    let most = signature.arguments.len() - usize::from(signature.asynchronous);
    if arguments.len() > most {
        return Err(format!("XLL expects at most {most} arguments"));
    }
    let mut arguments = arguments.iter();
    let mut request = Out::default();
    request.u8(2);
    request.name(&registration.procedure);
    request.u32(codes.len() as u32);
    for code in codes {
        request.name(code);
    }
    let here = context.as_ref().and_then(|context| context.caller()).map(|cell| cell.sheet());
    for kind in &signature.arguments {
        if *kind == XllType::AsyncHandle {
            request.number(awaited.unwrap_or_default() as f64);
            continue;
        }
        let mut value = arguments.next().cloned().unwrap_or_else(CalcValue::missing);
        if !kind.allows_reference()
            && let Some(reference) = value.as_reference()
        {
            let context = context.as_mut().ok_or("dc-snz.2: XLL reference needs a reader")?;
            match context.read_argument(reference)? {
                ReferenceRead::Value(read) => value = read,
                // The read asked for this formula to be calculated again after the cell it needs.
                ReferenceRead::Pending => return Err(UNCALCED_RETURN.into()),
            }
        }
        if let Some(scalar) = kind.scalar() {
            if value.as_error().is_some() {
                return failed(WorksheetErrorCode::Value);
            }
            value = match coerce(value, scalar) {
                Ok(value) => value,
                Err((_, why)) if why.contains("dc-snz.") => return Err(why),
                Err(_) => return failed(WorksheetErrorCode::Value),
            };
            if let Some(number) = value.as_number() {
                match whole_argument(*kind, number) {
                    Some(number) => value = CalcValue::number(number),
                    None => return failed(WorksheetErrorCode::Num),
                }
            }
        }
        put(*kind, &value, &mut request, &mut addin.state.borrow_mut().sheets, here)?;
    }

    let mut frame = Frame::entry(addin, registration, context);
    let reply = addin.request(&request, &mut |call| frame.serve(call));
    if frame.uncalced {
        // The add-in was told that a cell is not calculated yet: whatever it returned is discarded.
        return Err(UNCALCED_RETURN.into());
    }
    let reply = reply?;
    if awaited.is_some() {
        return Ok(Entered::Waiting);
    }
    let returned = In(&reply).operand(&addin.state.borrow().sheets, here)?;
    returned.value.map(|value| Entered::Value(normalize_return(value)))
}

/// One argument as `guest.js` takes it for its type.
fn put(
    kind: XllType,
    value: &CalcValue,
    out: &mut Out,
    sheets: &mut SheetMap,
    here: Option<calc_value::SheetId>,
) -> Result<(), String> {
    match kind {
        XllType::Oper12Reference => {
            if let Some([area]) = value.as_reference().map(|reference| reference.areas())
                && Some(area.sheet()) == here
            {
                out.local(area.first(), area.last());
                return Ok(());
            }
            out.value(value, sheets)
        }
        XllType::Oper12 => out.value(value, sheets),
        // [`whole_argument`] made the number whole where the type asks for it.
        XllType::Double | XllType::DoublePointer | XllType::UShort | XllType::Short | XllType::ShortPointer | XllType::Int
        | XllType::IntPointer => {
            out.number(numeric(value)?);
            Ok(())
        }
        XllType::Boolean | XllType::BooleanPointer => {
            out.value(&CalcValue::logical(numeric(value)? != 0.), sheets)
        }
        XllType::Fp12 => {
            let numbers = |value: &CalcValue| value.as_number().is_some();
            let fits = match value.core_ref() {
                CoreRef::Array(array) => array.iter_row_major().all(numbers),
                _ => numbers(value),
            };
            if fits { out.value(value, sheets) } else { Err("FP12 requires numbers".into()) }
        }
        _ => match value.core_ref() {
            CoreRef::Text(_) => out.value(value, sheets),
            _ => Err("XLL requires a text argument".into()),
        },
    }
}

/// An asynchronous call that was entered. Dropped while it waits, because its formula was calculated anew, edited
/// or removed, what the add-in returns for it later is dropped too.
#[derive(Debug)]
struct AsyncCall {
    addin: Rc<Addin>,
    request: u64,
    /// Its value, when the function was not entered: an argument has no value of its type.
    value: Option<CalcValue>,
}

impl UserFunctionInvocation for AsyncCall {
    fn resume(&mut self, context: &mut dyn UserFunctionContext, _quantum: u64) -> Result<UserFunctionStep, String> {
        let request = self.request;
        Ok(match self.value.take().or_else(|| context.take_async_result(request)) {
            Some(value) => UserFunctionStep::Complete(value),
            None => UserFunctionStep::Awaiting { request },
        })
    }
}

impl Drop for AsyncCall {
    fn drop(&mut self) {
        if let Ok(mut state) = self.addin.state.try_borrow_mut() {
            state.waiting.remove(&self.request);
        }
    }
}

impl UserFunction for PageFunction {
    fn register_id(&self) -> Option<u64> {
        Some(self.registration.id)
    }

    /// A `#` function that gets a reference is volatile, as Excel treats it.
    fn always_beyond_arguments(&self) -> Option<calc_func::BeyondArguments> {
        let signature = &self.registration.signature;
        if signature.asynchronous {
            Some(calc_func::BeyondArguments::Later)
        } else if signature.volatile || signature.macro_equivalent && signature.arguments.iter().any(|kind| kind.allows_reference()) {
            Some(calc_func::BeyondArguments::Volatile)
        } else {
            None
        }
    }

    fn allows_concurrent_async(&self) -> bool {
        self.registration.signature.asynchronous
    }

    fn begin_call(
        &self,
        arguments: &[CalcValue],
        _frame: UserInvocationFrame,
        context: &mut dyn UserFunctionContext,
    ) -> Result<Option<Box<dyn UserFunctionInvocation>>, String> {
        let live = self.registration.is_live() && !self.addin.state.borrow().closed;
        if !live || !self.registration.signature.asynchronous {
            return Ok(None);
        }
        let request = new_async_request();
        let mut call = AsyncCall { addin: self.addin.clone(), request, value: None };
        self.addin.state.borrow_mut().waiting.insert(request);
        let entered = enter(&self.addin, &self.registration, arguments, Some(&mut *context), Some(request));
        if let Entered::Value(value) = entered.map_err(|why| told(why, context))? {
            call.value = Some(value);
        }
        Ok(Some(Box::new(call)))
    }

    /// A `#` function reads the last calculated value; the others are called again once a cell is ready.
    fn cached_reads(&self) -> bool {
        self.registration.signature.macro_equivalent
    }

    fn reevaluation_policy(&self) -> Option<UserReevaluationReason> {
        (!self.registration.signature.macro_equivalent && self.registration.macro_type != 2)
            .then_some(UserReevaluationReason::XllUncalcedUnwind)
    }

    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        self.invoke(arguments, None)
    }

    fn call_with_context(
        &self,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        self.invoke(arguments, Some(&mut *context)).map_err(|why| told(why, context))
    }
}

/// Tell the calculation too, when the reason is something not built.
fn told(why: String, context: &mut dyn UserFunctionContext) -> String {
    if let Some(owner) = crate::callbacks::owner(&why) {
        context.refuse_by("an XLL invocation capability is not modelled", owner);
    }
    why
}

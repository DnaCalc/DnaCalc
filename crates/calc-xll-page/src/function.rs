use crate::callbacks::Frame;
use crate::host::{Addin, Registration};
use crate::wire::{In, Out};
use calc_func::{ReferenceRead, UserFunction, UserFunctionContext, UserReevaluationReason};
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
    if signature.asynchronous {
        return Err("dc-snz.23: asynchronous functions are not supported in a page yet".into());
    }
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

/// Call a registered function: the native host's order of preparing arguments, entering and reading back.
pub(crate) fn invoke(
    addin: &Rc<Addin>,
    registration: &Rc<Registration>,
    arguments: &[CalcValue],
    mut context: Option<&mut dyn UserFunctionContext>,
) -> Result<CalcValue, String> {
    let signature = &registration.signature;
    if !registration.is_live() || addin.state.borrow().closed {
        return Ok(CalcValue::error(WorksheetErrorCode::Name));
    }
    if signature.volatile
        && let Some(context) = &mut context
    {
        context.set_volatile(true);
    }
    let codes = codes(signature)?;
    if arguments.len() > signature.arguments.len() {
        return Err(format!("XLL expects at most {} arguments", signature.arguments.len()));
    }
    let mut request = Out::default();
    request.u8(2);
    request.name(&registration.procedure);
    request.u32(codes.len() as u32);
    for code in codes {
        request.name(code);
    }
    let here = context.as_ref().and_then(|context| context.caller()).map(|cell| cell.sheet());
    for (index, kind) in signature.arguments.iter().enumerate() {
        let mut value = arguments.get(index).cloned().unwrap_or_else(CalcValue::missing);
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
                return Ok(CalcValue::error(WorksheetErrorCode::Value));
            }
            value = match coerce(value, scalar) {
                Ok(value) => value,
                Err((_, why)) if why.contains("dc-snz.") => return Err(why),
                Err(_) => return Ok(CalcValue::error(WorksheetErrorCode::Value)),
            };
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
    let returned = In(&reply).operand(&addin.state.borrow().sheets, here)?;
    returned.value.map(normalize_return)
}

/// One argument as `guest.js` takes it for its type.
fn put(
    kind: XllType,
    value: &CalcValue,
    out: &mut Out,
    sheets: &mut SheetMap,
    here: Option<calc_value::SheetId>,
) -> Result<(), String> {
    let within = |low: f64, high: f64, what: &str| {
        let number = numeric(value)?.trunc();
        if (low..=high).contains(&number) { Ok(number) } else { Err(format!("XLL {what} out of range")) }
    };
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
        XllType::Double | XllType::DoublePointer => {
            out.number(numeric(value)?);
            Ok(())
        }
        XllType::Boolean | XllType::BooleanPointer => {
            out.value(&CalcValue::logical(numeric(value)? != 0.), sheets)
        }
        XllType::UShort => {
            out.number(within(0., 65535., "unsigned short")?);
            Ok(())
        }
        XllType::Short | XllType::ShortPointer => {
            out.number(within(f64::from(i16::MIN), f64::from(i16::MAX), "short")?);
            Ok(())
        }
        XllType::Int | XllType::IntPointer => {
            out.number(within(f64::from(i32::MIN), f64::from(i32::MAX), "int")?);
            Ok(())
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

impl UserFunction for PageFunction {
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
        let result = self.invoke(arguments, Some(&mut *context));
        if let Err(why) = &result
            && let Some(owner) = crate::callbacks::owner(why)
        {
            context.refuse_by("an XLL invocation capability is not modelled", owner);
        }
        result
    }
}

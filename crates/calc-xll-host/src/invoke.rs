use crate::{
    callbacks::{self, Frame},
    native::{XllFunction, current_sheet},
};
use crate::stage::{ArgumentCrossing, CallOutcome, CallTrace, ResultRelease};
use calc_func::UserFunctionContext;
use calc_value::{CalcValue, CoreRef, ExcelText, WorksheetErrorCode};
use calc_xll_abi::*;

use libffi::middle::{Arg, Cif, CodePtr, Ret, Type};

#[derive(Default)]
struct Returned {
    word: usize,
    number: f64,
}
/// A call's record while it is being made (dc-svxa0).
pub(crate) struct Record {
    trace: CallTrace,
    /// Native code was entered.
    entered: bool,
    /// The outcome is already written.
    decided: bool,
}
fn step(stage: &mut Option<Record>, argument: usize, what: &'static str) {
    if let Some(record) = stage {
        record.trace.arguments[argument].steps.push(what);
    }
}
pub(crate) enum NativeReturn {
    Value(CalcValue, u32),
    Pending(callbacks::Pending),
}

/// Zeroes the stack below the caller before native code is entered (dc-q2nd).
///
/// Add-ins read uninitialised locals: xlOil's `xloSort` never sets `directions[0]` when the order
/// argument is omitted, so the sort direction is whatever bit the stack held there. The stack's
/// leftovers differ between builds (a cross-built exe sorted descending where the native one sorted
/// ascending, as Excel's recorded answer did). A zeroed stack makes such reads deterministic and
/// equal to a fresh Excel thread's. The sixteen kilobytes are small beside a native call.
#[inline(never)]
fn scrub_stack() {
    let mut zeros = [0u8; 16 * 1024];
    std::hint::black_box(&mut zeros);
}

pub(crate) fn call_interface(signature: &XllSignature) -> Cif {
    fn native_type(kind: XllType) -> Type {
        use XllType::*;
        match kind {
            Double => Type::f64(),
            Boolean | Short => Type::i16(),
            UShort => Type::u16(),
            Int => Type::i32(),
            Void | InPlace(_) => Type::void(),
            Oper12
            | Oper12Reference
            | Oper
            | OperReference
            | DoublePointer
            | BooleanPointer
            | ShortPointer
            | IntPointer
            | WideString
            | WideCountedString
            | WideStringInPlace
            | WideCountedStringInPlace
            | CString
            | CountedString
            | CStringInPlace
            | CountedStringInPlace
            | Fp
            | Fp12
            | Array
            | Array12
            | AsyncHandle => Type::pointer(),
        }
    }
    let arguments = signature
        .arguments
        .iter()
        .flat_map(|kind| std::iter::repeat_n(*kind, crate::grid::width(*kind)))
        .map(native_type)
        .collect::<Vec<_>>();
    Cif::new(arguments, native_type(signature.result))
}

impl XllFunction {
    pub(crate) fn invoke(
        &self,
        arguments: &[CalcValue],
        context: Option<&mut dyn UserFunctionContext>,
    ) -> Result<CalcValue, String> {
        let _reading = reading_with(context.as_ref().and_then(|context| context.environment()));
        let formula_entry = context.as_ref().is_some_and(|context| {
            context
                .invocation()
                .is_some_and(|frame| frame.formula_entry)
        });
        if formula_entry && self.registration.info.signature.asynchronous {
            return Err(
                "dc-snz.23: native async formula-entry needs an admitted continuation".into(),
            );
        }
        if self.registration.info.signature.thread_safe
            && self.registration.info.signature.asynchronous
        {
            return Err("dc-snz.23: thread-safe native async entry is not modelled".into());
        }
        let owner_only = context.as_ref().is_some_and(|context| {
            context
                .invocation()
                .is_some_and(|frame| frame.single_threaded)
        });
        if self.registration.info.signature.thread_safe
            && !formula_entry
            && !owner_only
            && !self.registration.rtd_on_owner.get()
        {
            let pool = self.state.borrow().workers.clone();
            if let Some(pool) = pool {
                if self.short_calls_here() {
                    let start = std::time::Instant::now();
                    let result = self.invoke_inline(arguments, context);
                    self.registration.short.note(start.elapsed());
                    return result;
                }
                return crate::worker::invoke(self, &pool, arguments, context);
            }
        }
        self.invoke_inline(arguments, context)
    }
    /// Whether the owner makes this thread-safe function's calls itself, being short. A call that
    /// is being recorded keeps the pool, whose steps the record shows.
    pub(crate) fn short_calls_here(&self) -> bool {
        self.registration.short.on_owner() && !crate::stage::enabled(&self.state.borrow().stage)
    }
    pub(crate) fn invoke_inline(
        &self,
        arguments: &[CalcValue],
        context: Option<&mut dyn UserFunctionContext>,
    ) -> Result<CalcValue, String> {
        self.invoke_inline_as(arguments, context, false)
    }
    pub(crate) fn invoke_run(&self, arguments: &[CalcValue]) -> Result<(CalcValue, bool), String> {
        let ran = self.start_inline(arguments, None, true)?;
        if let NativeReturn::Value(value, kind) = &ran {
            calc_xll_abi::log(|| format!("run -> operand type {kind:#x}, {value:?}"));
        }
        match ran {
            // Application.Run gives Null for it, where a formula gets 0 (PyXLL's macros without a result, Excel 16.0.20729).
            NativeReturn::Value(_, XL_MISSING) => Ok((CalcValue::missing(), false)),
            NativeReturn::Value(value, kind) => Ok((value, kind == XL_INT)),
            NativeReturn::Pending(_) => {
                Err("dc-snz.23: async Application.Run has no admitted continuation".into())
            }
        }
    }
    fn invoke_inline_as(
        &self,
        arguments: &[CalcValue],
        context: Option<&mut dyn UserFunctionContext>,
        as_run: bool,
    ) -> Result<CalcValue, String> {
        match self.start_inline(arguments, context, as_run)? {
            NativeReturn::Value(value, _) => Ok(value),
            NativeReturn::Pending(pending) => {
                callbacks::wait(pending.key, &pending.completion).map(normalize_return)
            }
        }
    }
    pub(crate) fn start_inline(
        &self,
        arguments: &[CalcValue],
        context: Option<&mut dyn UserFunctionContext>,
        as_run: bool,
    ) -> Result<NativeReturn, String> {
        let log = self.state.borrow().stage.clone();
        if !crate::stage::enabled(&log) {
            return self.start_inline_staged(arguments, context, as_run, &mut None);
        }
        let info = &self.registration.info;
        let mut record = Some(Record {
            trace: CallTrace {
                sequence: 0,
                registration: info.id,
                name: info.name.clone(),
                procedure: info.procedure.clone(),
                type_text: info.type_text.clone(),
                result_code: crate::stage::type_code(info.signature.result),
                worker: self.state.borrow().workers.is_none(),
                arguments: Vec::new(),
                callbacks: Vec::new(),
                callbacks_dropped: 0,
                outcome: CallOutcome::Pending,
            },
            entered: false,
            decided: false,
        });
        let result = self.start_inline_staged(arguments, context, as_run, &mut record);
        let Record { mut trace, entered, decided } = record.expect("the record stays");
        match (&result, &mut trace.outcome) {
            // The value the formula gets is the final one (an RTD input not yet admitted makes it #N/A).
            (Ok(NativeReturn::Value(last, _)), CallOutcome::Returned { value, .. }) if decided => {
                *value = last.clone();
            }
            (Ok(NativeReturn::Value(last, _)), outcome) if !decided => {
                *outcome = CallOutcome::Unavailable { value: last.clone() };
            }
            (Ok(NativeReturn::Pending(_)), outcome) => *outcome = CallOutcome::Pending,
            (Err(why), outcome) if why == UNCALCED_RETURN && entered => {
                *outcome = CallOutcome::Discarded;
            }
            (Err(why), outcome) => {
                *outcome = CallOutcome::Refused { entered, why: why.clone() };
            }
            _ => {}
        }
        crate::stage::push(&log, trace);
        result
    }
    fn start_inline_staged(
        &self,
        arguments: &[CalcValue],
        mut context: Option<&mut dyn UserFunctionContext>,
        as_run: bool,
        stage: &mut Option<Record>,
    ) -> Result<NativeReturn, String> {
        let _reading = reading_with(context.as_ref().and_then(|context| context.environment()));
        let r = &self.registration;
        let signature = &r.info.signature;
        if let Some(record) = stage {
            // Every declared parameter is listed with what the caller gave, entered or not.
            record.trace.arguments = signature
                .arguments
                .iter()
                .filter(|kind| **kind != XllType::AsyncHandle)
                .enumerate()
                .map(|(index, kind)| ArgumentCrossing {
                    code: crate::stage::type_code(*kind),
                    given: arguments.get(index).cloned().unwrap_or_else(CalcValue::missing),
                    passed: None,
                    wire: String::new(),
                    steps: Vec::new(),
                })
                .collect();
        }
        if r.uses.get() == 0 || self.state.borrow().closed {
            return Ok(NativeReturn::Value(
                CalcValue::error(WorksheetErrorCode::Name),
                XL_ERR,
            ));
        }
        if self.state.borrow().thread != crate::sys::current_thread_id() {
            return Err("dc-snz.2: XLL calls require the owning main lane in X1".into());
        }
        if signature.volatile {
            if let Some(context) = &mut context {
                context.set_volatile(true);
            }
        }
        let cif = &r.cif;
        if matches!(
            signature.result,
            XllType::WideStringInPlace
                | XllType::WideCountedStringInPlace
                | XllType::CStringInPlace
                | XllType::CountedStringInPlace
        ) || (signature.result == XllType::Void
            && !signature.asynchronous
            && r.info.macro_type != 2)
        {
            return Err("dc-snz.2: in-place return invocation is not modelled".into());
        }
        let expected = signature.arguments.len() - usize::from(signature.asynchronous);
        if arguments.len() > expected {
            return Err(format!("XLL expects at most {expected} arguments"));
        }
        let mut values = arguments.to_vec();
        values.resize(expected, CalcValue::missing());
        let mut arena = Arena::new();
        let mut old = crate::old::Operands::default();
        let mut grids = crate::grid::Grids::default();
        let mut slots = Vec::with_capacity(signature.arguments.len().max(4));
        let mut pending = signature
            .asynchronous
            .then(|| callbacks::owned_pending(&self.state, r, callbacks::AnswerBy::AsyncReturn))
            .transpose()?;
        let mut argument = 0;
        let sheet = current_sheet(&context);
        for kind in &signature.arguments {
            if *kind == XllType::AsyncHandle {
                let key = pending.as_ref().unwrap().key;
                let handle = XlOper12 {
                    value: XlValue12 {
                        big_data: XlBigData {
                            data: key as *mut u8,
                            byte_count: 0,
                        },
                    },
                    xltype: XL_BIG_DATA,
                };
                slots.push(arena.store(handle) as u64);
                continue;
            }
            let mut value = values[argument].clone();
            argument += 1;
            if !kind.allows_reference() {
                if let Some(reference) = value.as_reference() {
                    // Argument preparation is separate from entry (answer 13 B.5 step 1): a value
                    // argument whose producer is not calculated yet keeps the native procedure
                    // from being entered at all in this evaluation. The read has asked for the
                    // formula to be evaluated again after the producer; nothing here is kept.
                    match context
                        .as_mut()
                        .ok_or("dc-snz.2: XLL reference needs a reader")?
                        .read_argument(reference)?
                    {
                        calc_func::ReferenceRead::Value(read) => value = read,
                        calc_func::ReferenceRead::Pending => {
                            return Err(UNCALCED_RETURN.into());
                        }
                    }
                    step(stage, argument - 1, "reference read");
                }
            }
            if value.is_missing() {
                step(stage, argument - 1, "omitted");
            }
            let shows = |stage: &mut Option<Record>, error| {
                let value = CalcValue::error(error);
                if let Some(record) = stage {
                    record.decided = true;
                    record.trace.outcome = CallOutcome::NotEntered {
                        argument: argument - 1,
                        value: value.clone(),
                    };
                }
                Ok(NativeReturn::Value(value, XL_ERR))
            };
            let not_entered = |stage: &mut Option<Record>| shows(stage, WorksheetErrorCode::Value);
            // An array or area gives its first cell to a parameter that takes one value.
            if kind.scalar().is_some() && let Some(first) = value.as_array().map(|own| own.get(0, 0).cloned()) {
                value = first.unwrap_or_else(CalcValue::empty);
            }
            let typed = *kind;
            if let Some(kind) = kind.scalar() {
                if value.as_error().is_some() {
                    return not_entered(stage);
                }
                let before = stage.is_some().then(|| value.clone());
                value = match coerce(value, kind) {
                    Ok(value) => value,
                    Err((_, why)) if why.contains("dc-snz.") => return Err(why),
                    Err(_) => return not_entered(stage),
                };
                if let Some(number) = value.as_number() {
                    match whole_argument(typed, number) {
                        Some(number) => value = CalcValue::number(number),
                        None => return shows(stage, WorksheetErrorCode::Num),
                    }
                }
                if before.is_some_and(|before| before != value) {
                    step(
                        stage,
                        argument - 1,
                        match kind {
                            XL_NUM => "coerced to xltypeNum",
                            XL_BOOL => "coerced to xltypeBool",
                            _ => "coerced to xltypeStr",
                        },
                    );
                }
            }
            if crate::grid::takes(*kind) {
                match crate::grid::numbers(&value)? {
                    Some(numbers) => value = numbers,
                    None => return not_entered(stage),
                }
            }
            let ansi = match kind {
                XllType::CString | XllType::CStringInPlace => Some(false),
                XllType::CountedString | XllType::CountedStringInPlace => Some(true),
                _ => None,
            };
            let ansi = match (ansi, value.core_ref()) {
                (Some(counted), calc_value::CoreRef::Text(text)) => match old.text(text.utf16_code_units(), counted) {
                    Some(at) => Some(at as u64),
                    None => return not_entered(stage),
                },
                _ => None,
            };
            // Match cached calls by the values actually passed to native code,
            // after reference reads, missing-argument padding and ABI coercion.
            values[argument - 1] = value.clone();
            let current_named = sheet.is_some_and(|s| self.state.borrow().sheet_names.contains_key(&s));
            let sheets = &mut self.state.borrow_mut().sheets;
            let slot = match kind {
                kind if crate::grid::takes(*kind) => grids.pass(*kind, &value).map(|all| {
                    let last = all[all.len() - 1];
                    slots.extend(&all[..all.len() - 1]);
                    last
                }),
                _ if ansi.is_some() => Ok(ansi.unwrap_or_default()),
                XllType::Oper | XllType::OperReference => {
                    old.pass(&value, sheets, sheet.filter(|_| current_named)).map(|at| at as u64)
                }
                _ => {
                    let filled = signature.result == XllType::InPlace(slots.len() as u8 + 1);
                    marshal(*kind, &value, filled, &mut arena, sheets, sheet, current_named)
                }
            };
            match slot {
                Ok(slot) => {
                    if let Some(record) = stage {
                        let crossing = &mut record.trace.arguments[argument - 1];
                        crossing.wire = match kind {
                            // The operand the arena just stored is what native code will read.
                            XllType::Oper12 | XllType::Oper12Reference => crate::stage::xltype_name(
                                unsafe { (slot as *const XlOper12).read_unaligned() }.xltype,
                            ),
                            XllType::Oper | XllType::OperReference => {
                                crate::stage::xltype_name(unsafe { crate::old::flags(slot as usize) })
                            }
                            kind => crate::stage::c_type(*kind).to_owned(),
                        };
                        crossing.passed = Some(value);
                    }
                    slots.push(slot)
                }
                Err(why) => {
                    return Err(why);
                }
            }
        }
        let sheet = current_sheet(&context);
        let provider = if self.bound {
            context.as_ref().and_then(|c| c.callable_identity())
        } else {
            None
        };
        let mut frame = Frame {
            // Application.Run gives a function the rights of a command: PyXLL runs its macros by one.
            kind: if as_run || r.info.macro_type == 2 {
                callbacks::FrameKind::Macro
            } else {
                callbacks::FrameKind::Entry
            },
            state: self.state.clone(),
            module: r.module.clone(),
            origin: r.origin.clone(),
            context,
            signature: (!as_run && r.info.macro_type != 2).then(|| signature.clone()),
            provider,
            rtd_subscriptions: Default::default(),
            transient: Vec::new(),
            uncalced: false,
            began: self.state.borrow().workbook.as_ref().and_then(|own| own.active_sheet()),
            called_at: 0,
            stage: stage.is_some().then(Default::default),
        };
        if let Some(record) = stage {
            record.entered = true;
        }
        let guard = unsafe { callbacks::enter(&mut frame) };
        let mut returned = Returned::default();
        let ffi_arguments = slots.iter().map(Arg::new).collect::<Vec<_>>();
        let output = match signature.result {
            XllType::Double => Ret::new(&mut returned.number),
            XllType::Void | XllType::InPlace(_) => Ret::void(),
            _ => Ret::new(&mut returned.word),
        };
        scrub_stack();
        unsafe {
            if let Some(pending) = &mut pending {
                pending.enter(r);
            }
            cif.call_return_into(CodePtr(r.info.address as *mut _), &ffi_arguments, output);
        }
        let mut auto_free = None;
        let mut result = if let Some(pending) = pending {
            Ok(NativeReturn::Pending(pending))
        } else if frame.uncalced {
            // A callback answered status 64: this attempt's return is discarded, never converted
            // as a value (B.5 step 5). Only the measured cleanup runs: an operand the host
            // allocated (xlbitXLFree) is released, and a DLLFree operand goes back to the add-in's
            // xlAutoFree12, as Excel 16.0.20527 does after 64 (x17, D.2).
            if matches!(signature.result, XllType::Oper12 | XllType::Oper12Reference)
                && returned.word != 0
            {
                let pointer = returned.word as *mut XlOper12;
                let flags = unsafe { pointer.read_unaligned().xltype };
                if flags & DLL_FREE != 0 {
                    auto_free = r
                        .module
                        .auto_free12()
                        .ok()
                        .map(|address| (address, pointer));
                } else if flags & XL_FREE != 0 {
                    callbacks::free(&self.state, &unsafe { pointer.read_unaligned() });
                }
            } else if matches!(signature.result, XllType::Oper | XllType::OperReference)
                && returned.word != 0
                && unsafe { crate::old::flags(returned.word) } & DLL_FREE != 0
            {
                let free = r.module.address("xlAutoFree").ok();
                auto_free = free.map(|address| (address, returned.word as *mut XlOper12));
            }
            Err(UNCALCED_RETURN.into())
        } else {
            let kind = match signature.result {
                XllType::Oper12 | XllType::Oper12Reference if returned.word != 0 => unsafe {
                    (returned.word as *const XlOper12).read_unaligned().xltype & TYPE_MASK
                },
                XllType::Oper | XllType::OperReference if returned.word != 0 => unsafe {
                    crate::old::flags(returned.word) & TYPE_MASK
                },
                XllType::Short | XllType::UShort | XllType::Int => XL_INT,
                _ => XL_NUM,
            };
            // The returned operand's type and ownership bits, read before conversion releases it.
            let wire = stage.is_some().then(|| match signature.result {
                XllType::Oper12 | XllType::Oper12Reference if returned.word == 0 => {
                    (0, "null XLOPER12 *".to_owned())
                }
                XllType::Oper12 | XllType::Oper12Reference => {
                    let flags = unsafe { (returned.word as *const XlOper12).read_unaligned() }.xltype;
                    (flags, crate::stage::xltype_name(flags))
                }
                XllType::Oper | XllType::OperReference if returned.word != 0 => {
                    let flags = unsafe { crate::old::flags(returned.word) };
                    (flags, crate::stage::xltype_name(flags))
                }
                XllType::InPlace(n) => (0, format!("argument {n}, modified in place")),
                XllType::Void => (0, "argument 1, modified in place".to_owned()),
                kind => (0, crate::stage::c_type(kind).to_owned()),
            });
            let converted = unsafe {
                self.convert_return(signature.result, &slots, returned, sheet, &mut auto_free)
            };
            if let (Some(record), Some((flags, wire)), Ok(value)) = (stage.as_mut(), wire, &converted) {
                record.decided = true;
                record.trace.outcome = CallOutcome::Returned {
                    wire,
                    returned: value.clone(),
                    value: normalize_return(value.clone()),
                    release: if flags & DLL_FREE != 0 {
                        ResultRelease::AutoFree12
                    } else if flags & XL_FREE != 0 {
                        ResultRelease::XlFree
                    } else {
                        ResultRelease::None
                    },
                };
            }
            converted
                .map(normalize_return)
                .map(|value| NativeReturn::Value(value, kind))
        };
        drop(guard);
        if let (Some(record), Some((calls, dropped))) = (stage.as_mut(), frame.stage.take()) {
            record.trace.callbacks = calls;
            record.trace.callbacks_dropped = dropped;
        }
        if let Some((address, pointer)) = auto_free {
            // The result is copied; xlAutoFree12 now runs on this thread, before any other
            // entry, in its own free-only frame: only xlFree is served there (Excel 16.0.20527
            // terminated on other callbacks; x13 MyFreeFrame). A refused callback refuses the
            // calling formula through its context.
            let context = frame.context.take();
            let mut free_frame = Frame::free_only(
                self.state.clone(),
                r.module.clone(),
                r.origin.clone(),
                context,
            );
            let free_guard = unsafe { callbacks::enter(&mut free_frame) };
            // ubs:ignore -- xlAutoFree12 has this fixed ABI and is a resolved export of the leased module.
            let free: unsafe extern "system" fn(*mut XlOper12) =
                unsafe { std::mem::transmute(address) };
            unsafe { free(pointer) };
            drop(free_guard);
            frame.context = free_frame.context.take();
        }
        if matches!(&result, Ok(NativeReturn::Value(..)))
            && !frame.uncalced
            && let Some(provider) = frame.provider
            && let Some(caller) = frame.context.as_ref().and_then(|context| context.caller())
        {
            let service = frame.state.borrow().rtd.clone();
            if let Some(service) = service {
                let mut inputs = frame.rtd_subscriptions.clone();
                if inputs.is_empty() {
                    let context = frame.context.as_mut().unwrap();
                    for (topic, lease) in service.cached_call_inputs(provider, caller, &values)? {
                        // The old formula's input may have retired. A recovered
                        // native signal is queued for normal P07 admission; its
                        // cached UDF output cannot publish ahead of that input.
                        let admitted = context.rtd_value(&topic, lease)?;
                        let newer_initial =
                            service
                                .initial_value(&topic, lease)
                                .is_some_and(|(sequence, _)| {
                                    admitted
                                        .as_ref()
                                        .is_none_or(|held| sequence > held.sequence)
                                });
                        if admitted.is_none() || newer_initial {
                            result = Ok(NativeReturn::Value(
                                CalcValue::error(WorksheetErrorCode::NA),
                                XL_ERR,
                            ));
                        }
                        inputs.insert(lease);
                    }
                }
                r.origin.rtd_providers.borrow_mut().insert(provider);
                service.finish_call(
                    provider,
                    caller,
                    frame
                        .context
                        .as_ref()
                        .and_then(|context| context.invocation())
                        .ok_or("dc-snz.23: RTD declaration needs an invocation identity")?
                        .id,
                    &values,
                    &frame.rtd_subscriptions.iter().copied().collect::<Vec<_>>(),
                    &inputs.iter().copied().collect::<Vec<_>>(),
                    matches!(&result, Ok(NativeReturn::Value(value, _)) if crate::no_answer_yet(value)),
                )?;
            }
        }
        result
    }
    /// Copy a native return into a value. A DLLFree result's xlAutoFree12 is not called here:
    /// `auto_free` receives its address and pointer for the caller's free-only frame.
    unsafe fn convert_return(
        &self,
        kind: XllType,
        slots: &[u64],
        result: Returned,
        sheet: Option<calc_value::SheetId>,
        auto_free: &mut Option<(usize, *mut XlOper12)>,
    ) -> Result<CalcValue, String> {
        let r = &self.registration;
        let ptr = result.word as *mut XlOper12;
        let value = match kind {
            XllType::Oper12 | XllType::Oper12Reference => {
                // Copy before the next entry into this module, including xlAutoFree12. The raw
                // bytes are taken before conversion follows any pointer, so a refused result
                // names exactly what the add-in returned (answer 13, step 0).
                let raw = (!ptr.is_null()).then(|| unsafe { calc_xll_abi::snapshot_operand(ptr) });
                let flags = raw.map_or(0, |raw| {
                    u32::from_le_bytes([raw[24], raw[25], raw[26], raw[27]])
                });
                let copy = if raw.is_some() && no_cell_shows(flags) {
                    Ok(CalcValue::error(WorksheetErrorCode::Num))
                } else {
                    unsafe { from_oper(ptr, &self.state.borrow().sheets, sheet) }.map_err(|why| {
                        match &raw {
                            Some(raw) => format!(
                                "{why} (returned operand {})",
                                calc_xll_abi::operand_snapshot_text(raw)
                            ),
                            None => why,
                        }
                    })
                };
                if flags & DLL_FREE != 0 {
                    match r.module.auto_free12() {
                        Ok(address) => *auto_free = Some((address, ptr)),
                        Err(why) => {
                            return Err(format!(
                                "dc-snz.2: DLLFree result has no xlAutoFree12: {why}"
                            ));
                        }
                    }
                } else if flags & XL_FREE != 0 {
                    callbacks::free(&self.state, &unsafe { ptr.read_unaligned() });
                }
                copy?
            }
            XllType::Oper | XllType::OperReference => {
                let copy = unsafe { crate::old::read(result.word, &self.state.borrow().sheets, sheet) };
                if result.word != 0 && unsafe { crate::old::flags(result.word) } & DLL_FREE != 0 {
                    let free = r.module.address("xlAutoFree");
                    let free = free.map_err(|why| format!("dc-snz.2: DLLFree result has no xlAutoFree: {why}"))?;
                    *auto_free = Some((free, ptr));
                } else if result.word != 0 && unsafe { crate::old::flags(result.word) } & XL_FREE != 0 {
                    unsafe { callbacks::free_old(&self.state, result.word) };
                }
                copy?
            }
            XllType::Double => CalcValue::number(result.number),
            XllType::Boolean => CalcValue::logical(result.word as i16 != 0),
            XllType::UShort => CalcValue::number(f64::from(result.word as u16)),
            XllType::Short => CalcValue::number(f64::from(result.word as i16)),
            XllType::Int => CalcValue::number(f64::from(result.word as i32)),
            XllType::Void => {
                if r.info.macro_type == 2 {
                    CalcValue::number(0.)
                } else if r
                    .info
                    .signature
                    .arguments
                    .first()
                    .is_some_and(|t| t.is_pointer())
                {
                    unsafe {
                        self.pointer_return(
                            r.info.signature.arguments[0],
                            slots[0] as usize,
                            sheet,
                        )?
                    }
                } else {
                    return Err(
                        "dc-snz.2: synchronous > in-place return requires a pointer first argument"
                            .into(),
                    );
                }
            }
            XllType::InPlace(n) => {
                let arguments = &r.info.signature.arguments;
                let index = usize::from(n) - 1;
                let kind = arguments[index];
                let first: usize = arguments[..index].iter().map(|kind| crate::grid::width(*kind)).sum();
                match kind {
                    XllType::Array | XllType::Array12 => unsafe { crate::grid::read(kind, &slots[first..first + 3]) }?,
                    kind => unsafe { self.pointer_return(kind, slots[first] as usize, sheet) }?,
                }
            }
            kind => unsafe { self.pointer_return(kind, result.word, sheet)? },
        };
        Ok(value)
    }
    unsafe fn pointer_return(
        &self,
        kind: XllType,
        pointer: usize,
        sheet: Option<calc_value::SheetId>,
    ) -> Result<CalcValue, String> {
        if pointer == 0 {
            return Ok(CalcValue::error(WorksheetErrorCode::Num));
        }
        Ok(match kind {
            XllType::Oper12 | XllType::Oper12Reference
                if no_cell_shows(unsafe { (pointer as *const XlOper12).read_unaligned() }.xltype) =>
            {
                CalcValue::error(WorksheetErrorCode::Num)
            }
            XllType::Oper12 | XllType::Oper12Reference => unsafe {
                from_oper(
                    pointer as *const XlOper12,
                    &self.state.borrow().sheets,
                    sheet,
                )
            }?,
            XllType::Oper | XllType::OperReference => unsafe {
                crate::old::read(pointer, &self.state.borrow().sheets, sheet)
            }?,
            XllType::DoublePointer => {
                CalcValue::number(unsafe { (pointer as *const f64).read_unaligned() })
            }
            XllType::BooleanPointer => {
                CalcValue::logical(unsafe { (pointer as *const i16).read_unaligned() } != 0)
            }
            XllType::ShortPointer => CalcValue::number(f64::from(unsafe {
                (pointer as *const i16).read_unaligned()
            })),
            XllType::IntPointer => CalcValue::number(f64::from(unsafe {
                (pointer as *const i32).read_unaligned()
            })),
            XllType::WideCountedString | XllType::WideCountedStringInPlace => {
                let oper = XlOper12 {
                    value: XlValue12 {
                        string: pointer as *mut u16,
                    },
                    xltype: XL_STR,
                };
                unsafe { from_oper(&oper, &self.state.borrow().sheets, sheet) }?
            }
            XllType::WideString | XllType::WideStringInPlace => {
                let ptr = pointer as *const u16;
                let mut units = Vec::new();
                while units.len() < 32768 {
                    let c = unsafe { ptr.add(units.len()).read_unaligned() };
                    if c == 0 {
                        break;
                    }
                    units.push(c);
                }
                if units.len() > 32767 {
                    return Err("unterminated XLL UTF-16 string".into());
                }
                CalcValue::text(ExcelText::from_utf16_code_units(units))
            }
            XllType::CString | XllType::CStringInPlace => unsafe { crate::old::text(pointer, false) },
            XllType::CountedString | XllType::CountedStringInPlace => unsafe { crate::old::text(pointer, true) },
            XllType::Fp | XllType::Fp12 => unsafe { crate::grid::read(kind, &[pointer as u64]) }?,
            _ => return Err(format!("dc-snz.2: return ABI {kind:?} not modelled")),
        })
    }
}

/// Whether an `XLOPER12` with these flags has a type that Excel doesn't take from a function: the formula shows #NUM!
/// (Excel 16.0.20729), as for an `XLOPER`.
fn no_cell_shows(flags: u32) -> bool {
    !matches!(
        flags & TYPE_MASK,
        0 | XL_NUM | XL_STR | XL_BOOL | XL_REF | XL_ERR | XL_MULTI | XL_MISSING | XL_NIL | XL_SREF | XL_INT | XL_BIG_DATA
    )
}

fn marshal(
    kind: XllType,
    value: &CalcValue,
    // The function writes its result here, whatever the type says.
    written: bool,
    arena: &mut Arena,
    sheets: &mut SheetMap,
    current_sheet: Option<calc_value::SheetId>,
    current_named: bool,
) -> Result<u64, String> {
    use XllType::*;
    Ok(match kind {
        Oper12 | Oper12Reference => {
            if kind == Oper12Reference {
                if let Some(reference) = value.as_reference() {
                    if let [area] = reference.areas() {
                        // XL_SREF needs xlSheetNm to name the caller's sheet; without a bound name the
                        // add-in would get xlretFailed, so the reference carries its sheet as XL_REF.
                        if current_named && Some(area.sheet()) == current_sheet {
                            return Ok(arena.store(XlOper12 {
                                value: XlValue12 {
                                    single_reference: XlSRef12 {
                                        count: 1,
                                        rectangle: XlRef12 {
                                            row_first: (area.first().row() - 1) as i32,
                                            row_last: (area.last().row() - 1) as i32,
                                            col_first: (area.first().column() - 1) as i32,
                                            col_last: (area.last().column() - 1) as i32,
                                        },
                                    },
                                },
                                xltype: XL_SREF,
                            }) as u64);
                        }
                    }
                }
            }
            let wire = arena.oper(value, sheets)?;
            arena.store(wire) as u64
        }
        Double => numeric(value)?.to_bits(),
        DoublePointer => {
            let oper = arena.store(XlOper12::number(numeric(value)?));
            oper as u64
        }
        Boolean => u64::from(numeric(value)? != 0.),
        UShort => {
            // [`whole_argument`] made the number whole and in range, here and for the types below.
            numeric(value)? as u64
        }
        Short | ShortPointer | BooleanPointer => {
            let n = numeric(value)?;
            let n = if kind == BooleanPointer { f64::from(u8::from(n != 0.)) } else { n };
            if kind == Short {
                n as i16 as u64
            } else {
                arena.short(n as i16) as u64
            }
        }
        Int | IntPointer => {
            let n = numeric(value)?;
            if kind == Int {
                n as i32 as u64
            } else {
                arena.int(n as i32) as u64
            }
        }
        WideString | WideCountedString | WideStringInPlace | WideCountedStringInPlace => {
            let CoreRef::Text(text) = value.core_ref() else {
                return Err("XLL requires a text argument".into());
            };
            arena.wide(
                text.utf16_code_units(),
                matches!(kind, WideCountedString | WideCountedStringInPlace),
                written || matches!(kind, WideStringInPlace | WideCountedStringInPlace),
            )? as u64
        }
        Fp12 => arena.fp12(&all_numbers(value)?)? as u64,
        _ => return Err(format!("dc-snz.2: argument ABI {kind:?} not modelled")),
    })
}

/// The numbers of an array argument (`K%`), as Excel gives them to a registered function: a blank cell is 0, TRUE is 1 and
/// the text "7" is 7. Other text and errors make the call `#VALUE!`.
fn all_numbers(value: &CalcValue) -> Result<CalcValue, String> {
    let number = |value: &CalcValue| {
        if value.is_empty() {
            return Ok(CalcValue::number(0.));
        }
        if value.as_number().is_some() {
            return Ok(value.clone());
        }
        if value.is_missing() || value.as_error().is_some() {
            return Err("FP12 requires numbers".to_owned());
        }
        coerce(value.clone(), XL_NUM).map_err(|_| "FP12 requires numbers".to_owned())
    };
    let Some(array) = value.as_array() else { return number(value) };
    let shape = array.shape();
    let cells = (0..shape.rows).flat_map(|r| (0..shape.cols).map(move |c| (r, c)));
    let numbers = cells.map(|(r, c)| number(array.get(r, c).unwrap())).collect::<Result<Vec<_>, _>>()?;
    Ok(CalcValue::array(calc_value::CalcArray::new(shape, numbers).ok_or("invalid FP12 shape")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{Module, Registration, RegistrationInfo};
    use std::rc::Rc;

    /// Measured in Excel 16.0.20729 with a function registered `QK%`.
    #[test]
    fn number_arrays_take_blanks_logicals_and_numeric_text() {
        let text = |text: &str| CalcValue::text(calc_value::ExcelText::from_interop_assignment(text));
        let shape = calc_value::ArrayShape { rows: 1, cols: 4 };
        let row = |last: CalcValue| {
            let cells = vec![CalcValue::empty(), CalcValue::logical(true), text("7"), last];
            CalcValue::array(calc_value::CalcArray::new(shape, cells).unwrap())
        };
        let numbers = all_numbers(&row(CalcValue::number(5.))).unwrap();
        let numbers: Vec<_> = (0..4).map(|c| numbers.as_array().unwrap().get(0, c).unwrap().as_number().unwrap()).collect();
        assert_eq!(numbers, [0., 1., 7., 5.]);
        assert!(all_numbers(&row(text("x"))).is_err());
        assert!(all_numbers(&CalcValue::missing()).is_err());
    }

    /// Native-only: dc-xiqbe.2. A reference argument on the caller's sheet is passed as XL_SREF
    /// only when xlSheetNm can name that sheet; otherwise as XL_REF carrying the sheet identity.
    #[test]
    fn reference_argument_is_sref_only_when_the_sheet_is_named() {
        let mut ids = calc_value::IdAllocator::<calc_value::SheetId>::new();
        let sheet = ids.issue().unwrap();
        let cell = calc_value::CellKey::new(sheet, 2, 3).unwrap();
        let value = CalcValue::reference(calc_value::ReferenceLike::cell(cell));
        for (named, expected) in [(true, XL_SREF), (false, XL_REF)] {
            let mut arena = Arena::new();
            let mut sheets = SheetMap::default();
            let slot = marshal(XllType::Oper12Reference, &value, false, &mut arena, &mut sheets, Some(sheet), named).unwrap();
            let oper = unsafe { (slot as *const XlOper12).read_unaligned() };
            assert_eq!(oper.xltype & TYPE_MASK, expected, "named={named}");
            if !named {
                assert_eq!(sheets.decode(unsafe { oper.value.reference.sheet }), Some(sheet));
            }
        }
    }

    /// Every byte defined, padding included, as native code would leave it.
    #[repr(C, align(8))]
    struct Bytes([u8; 32]);
    unsafe extern "system" fn unknown_kind() -> *mut XlOper12 {
        thread_local! {
            static RESULT: std::cell::UnsafeCell<Bytes> = const {
                let mut bytes = [0x5au8; 32];
                bytes[0] = 99;
                bytes[1] = 0;
                bytes[2] = 0;
                bytes[3] = 0;
                bytes[24] = 0x02;
                bytes[25] = 0x08;
                bytes[26] = 0;
                bytes[27] = 0;
                std::cell::UnsafeCell::new(Bytes(bytes))
            };
        }
        RESULT.with(|cell| cell.get().cast::<XlOper12>())
    }
    /// Native-only: calls a native export through the registered libffi route. A returned
    /// operand the host cannot convert refuses with its raw bytes, taken before conversion.
    #[test]
    fn unconvertible_return_reports_its_raw_operand() {
        let host = crate::XllHost::new(0);
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let signature = XllSignature::parse("Q").unwrap();
        let registration = Rc::new(Registration {
            info: RegistrationInfo {
                id: 1,
                name: "UnknownKind".into(),
                procedure: "unknown_kind".into(),
                type_text: "Q".into(),
                signature: signature.clone(),
                address: unknown_kind as *const () as usize,
                module: module.path.clone(),
                origin: module.path.clone(),
                use_count: 1,
                macro_type: 1,
                docs: Default::default(),
            },
            module: module.clone(),
            origin: module,
            uses: std::cell::Cell::new(1),
            cif: call_interface(&signature),
            rtd_on_owner: std::cell::Cell::new(false),
            short: Default::default(),
        });
        let function = XllFunction {
            early: false,
            parallel: 1,
            state: host.state.clone(),
            registration,
            bound: false,
        };
        let why = function.invoke(&[], None).unwrap_err();
        assert_eq!(
            why,
            format!(
                "dc-snz.2: XLL type 0x802 has no worksheet value conversion (returned operand xltype 0x0802 (kind 0x0802), bytes 63000000{}02080000{})",
                "5a".repeat(20),
                "5a".repeat(4)
            )
        );
    }
    /// Native-only: both synchronous and asynchronous native values use this publication step.
    #[test]
    fn native_publication_never_exposes_nonfinite_or_missing_values() {
        for value in [CalcValue::missing(), CalcValue::empty()] {
            assert_eq!(normalize_return(value), CalcValue::number(0.));
        }
        for n in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                normalize_return(CalcValue::number(n)),
                CalcValue::error(WorksheetErrorCode::Num)
            );
        }
        assert_eq!(
            normalize_return(CalcValue::number(42.)),
            CalcValue::number(42.)
        );
    }
}

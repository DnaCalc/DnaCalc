//! Descriptor decoding for vtables and IDispatch. Both produce the same Call.
use crate::{
    enumeration::NEW_ENUM,
    projection::State,
    runtime::{Wrapper, abi, error},
    values::{self, Objects},
};
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, InterfaceId, InvokeKind, Member, ParamFlag,
    descriptor::TypeRef,
};
use std::{ffi::c_void, ptr, rc::Rc};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, Variant::*},
    },
    core::{GUID, HRESULT, IUnknown, Interface, PCWSTR},
};

fn pick(interface: InterfaceId, dispid: i32, flags: u16) -> Option<&'static Member> {
    let descriptor = Descriptor::get();
    [
        (DISPATCH_PROPERTYPUTREF.0, InvokeKind::Putref),
        (DISPATCH_PROPERTYPUT.0, InvokeKind::Put),
        (DISPATCH_METHOD.0, InvokeKind::Method),
        (DISPATCH_PROPERTYGET.0, InvokeKind::Get),
    ]
    .into_iter()
    .filter(|(flag, _)| flags & *flag != 0)
    .find_map(|(_, kind)| descriptor.member_by_dispid(interface, dispid, kind))
    // Automation permits clients to ask a method through PROPERTYGET (Office.Item).
    .or_else(|| {
        (flags & DISPATCH_PROPERTYGET.0 != 0)
            .then(|| descriptor.member_by_dispid(interface, dispid, InvokeKind::Method))
            .flatten()
    })
}

/// The member of the host's own that a client asks for by its dispatch identifier.
fn own_member(members: &'static [Member], dispid: i32, flags: u16) -> Option<&'static Member> {
    let asked = |member: &&Member| match member.invoke {
        InvokeKind::Putref => flags & DISPATCH_PROPERTYPUTREF.0 != 0,
        InvokeKind::Put => flags & DISPATCH_PROPERTYPUT.0 != 0,
        InvokeKind::Method => flags & DISPATCH_METHOD.0 != 0,
        InvokeKind::Get => flags & DISPATCH_PROPERTYGET.0 != 0,
    };
    members.iter().filter(|member| member.dispid == dispid).find(asked)
}

pub(crate) unsafe extern "system" fn names(
    this: *mut Wrapper,
    iid: *const GUID,
    names: *const PCWSTR,
    count: u32,
    _: u32,
    ids: *mut i32,
) -> HRESULT {
    abi(|| {
        if iid.is_null() || names.is_null() || ids.is_null() {
            return E_POINTER;
        }
        if unsafe { *iid } != GUID::zeroed() {
            return DISP_E_UNKNOWNINTERFACE;
        }
        let wrapper = unsafe { &*this };
        let state = match wrapper.state() {
            Ok(state) => state,
            Err(e) => return error(&e, ptr::null_mut()),
        };
        if count == 0 || count as usize > isize::MAX as usize / size_of::<PCWSTR>() {
            return E_INVALIDARG;
        }
        let descriptor = Descriptor::get();
        let names = unsafe { std::slice::from_raw_parts(names, count as usize) };
        let ids = unsafe { std::slice::from_raw_parts_mut(ids, count as usize) };
        ids.fill(-1);
        if names.iter().any(|n| n.is_null()) {
            return E_POINTER;
        }
        let first = unsafe { names[0].to_string() }.unwrap_or_default();
        let mut members = descriptor.members(wrapper.target.interface);
        members.extend(state.own_members(&wrapper.target));
        let Some(member) = members
            .iter()
            .find(|member| member.name.eq_ignore_ascii_case(&first))
        else {
            calc_xll_abi::log(|| format!("{}.{first}: no such member", type_name(&wrapper.target)));
            return DISP_E_UNKNOWNNAME;
        };
        calc_xll_abi::log(|| format!("{}.{first} is member {}", type_name(&wrapper.target), member.dispid));
        ids[0] = member.dispid;
        let mut result = S_OK;
        for (name, out) in names.iter().zip(ids.iter_mut()).skip(1) {
            let text = unsafe { name.to_string() }.unwrap_or_default();
            // Getter and setter parameter lists may differ. Resolve a name on any overload
            // with this DISPID; Invoke checks it against the selected invocation kind.
            let found = members
                .iter()
                .filter(|m| m.dispid == member.dispid)
                .find_map(|m| {
                    m.arguments().position(|p| {
                        p.name
                            .as_deref()
                            .is_some_and(|n| n.eq_ignore_ascii_case(&text))
                    })
                });
            if let Some(position) = found {
                *out = position as i32;
            } else {
                calc_xll_abi::log(|| format!("{}.{first}: no argument {text}", type_name(&wrapper.target)));
                result = DISP_E_UNKNOWNNAME;
            }
        }
        result
    })
}

/// Some add-ins (PyXLL) count the closing NULs of a name, an address or a format in its BSTR.
fn drop_closing_nuls(member: &calc_object_model::Member, argument: &mut AutoValue) {
    if let AutoValue::Text(text) = argument
        && !matches!(member.name.as_str(), "Value" | "Value2")
        && let units = text.utf16_code_units()
        && units.last() == Some(&0)
    {
        let length = units.iter().rposition(|unit| *unit != 0).map_or(0, |at| at + 1);
        *argument = AutoValue::Text(calc_value::ExcelText::from_utf16_code_units(units[..length].to_vec()));
    }
}

pub(crate) fn type_name(target: &calc_object_model::ObjectRef) -> &'static str {
    let mut types = Descriptor::get().types();
    types.find(|(id, _)| *id == target.interface).map_or("?", |(_, own)| own.name.as_str())
}
fn log_failure(target: &calc_object_model::ObjectRef, member: &Member, result: &Result<(), AutoError>) {
    if let Err(why) = result {
        calc_xll_abi::log(|| format!("{}.{} {:?} failed: {why:?}", type_name(target), member.name, member.invoke));
    }
}

pub(crate) unsafe extern "system" fn invoke(
    this: *mut Wrapper,
    dispid: i32,
    iid: *const GUID,
    lcid: u32,
    flags: u16,
    params: *const DISPPARAMS,
    output: *mut VARIANT,
    exception: *mut EXCEPINFO,
    arg_error: *mut u32,
) -> HRESULT {
    abi(|| {
        if !output.is_null() {
            unsafe { output.write(VARIANT::default()) };
        }
        if !arg_error.is_null() {
            unsafe { *arg_error = 0 };
        }
        if iid.is_null() || params.is_null() {
            return E_POINTER;
        }
        if unsafe { *iid } != GUID::zeroed() {
            return DISP_E_UNKNOWNINTERFACE;
        }
        let wrapper = unsafe { &*this };
        let state = match wrapper.state() {
            Ok(s) => s,
            Err(e) => return error(&e, exception),
        };
        let own = || own_member(state.own_members(&wrapper.target), dispid, flags);
        let Some(member) = pick(wrapper.target.interface, dispid, flags).or_else(own) else {
            // Assigning to a property that has only a getter: Excel answers DISP_E_BADPARAMCOUNT,
            // which VBA shows as error 450 (dc-piw0 Q3: Shape.Type, .ID, .Connector).
            let assigns = flags & (DISPATCH_PROPERTYPUT.0 | DISPATCH_PROPERTYPUTREF.0) != 0;
            if assigns && pick(wrapper.target.interface, dispid, DISPATCH_PROPERTYGET.0).is_some()
            {
                return DISP_E_BADPARAMCOUNT;
            }
            calc_xll_abi::log(|| format!("{}: no member {dispid} for {flags:#x}", type_name(&wrapper.target)));
            return DISP_E_MEMBERNOTFOUND;
        };
        calc_xll_abi::log(|| format!("{}.{} {flags:#x} asked", type_name(&wrapper.target), member.name));
        if member.dispid == NEW_ENUM && let Some(items) = unsafe { enumerator(this) } {
            if !output.is_null() {
                unsafe { output.write(items.into()) };
            }
            return S_OK;
        }
        let result = (|| {
            let _lease = state.office.prepare(&wrapper.target, member)?;
            let _arguments = state.argument_scope();
            let params = unsafe { &*params };
            // `Workbooks("Book1")` in one call: a property without arguments of its own hands them
            // to the default member of the object it returns, as a type library's Invoke does.
            let mut target = wrapper.target.clone();
            let mut member = member;
            let between;
            let mut _held = None;
            if params.cArgs > 0 && member.invoke == InvokeKind::Get && member.arguments().next().is_none() {
                let call = Call { interface: target.interface, member, args: Vec::new(), lcid };
                between = state.call(&target, &call)?;
                _held = Some(state.result_values(std::slice::from_ref(&between)));
                let AutoValue::Object(object) = &between else {
                    return Err(AutoError::Status(DISP_E_BADPARAMCOUNT.0));
                };
                member = pick(object.interface, 0, DISPATCH_PROPERTYGET.0)
                    .ok_or(AutoError::Status(DISP_E_BADPARAMCOUNT.0))?;
                target = object.clone();
            }
            if params.cNamedArgs > params.cArgs
                || params.cArgs as usize > member.arguments().count()
            {
                return Err(AutoError::Status(DISP_E_BADPARAMCOUNT.0));
            }
            if (params.cArgs > 0 && params.rgvarg.is_null())
                || (params.cNamedArgs > 0 && params.rgdispidNamedArgs.is_null())
            {
                return Err(AutoError::Status(E_POINTER.0));
            }
            let declared: Vec<_> = member.arguments().collect();
            let raw = if params.cArgs == 0 {
                &[]
            } else {
                unsafe { std::slice::from_raw_parts(params.rgvarg, params.cArgs as usize) }
            };
            let named = if params.cNamedArgs == 0 {
                &[]
            } else {
                unsafe {
                    std::slice::from_raw_parts(params.rgdispidNamedArgs, params.cNamedArgs as usize)
                }
            };
            let slots = crate::arguments::bind(member, raw.len(), named).map_err(|error| {
                if !arg_error.is_null() {
                    unsafe { *arg_error = error.argument as u32 };
                }
                AutoError::Status(error.code)
            })?;
            let mut args = vec![AutoValue::Missing; declared.len()];
            for (raw_index, (&slot, raw_value)) in slots.iter().zip(raw).enumerate() {
                if !arg_error.is_null() {
                    unsafe { *arg_error = raw_index as u32 };
                }
                args[slot] = values::from_variant(&state, raw_value)?;
                drop_closing_nuls(member, &mut args[slot]);
            }
            let value = state.call(&target, &Call { interface: target.interface, member, args, lcid })?;
            let objects = state.result_values(std::slice::from_ref(&value));
            if !output.is_null() {
                unsafe { output.write(values::result_variant(&objects, &value, member)?) };
            }
            Ok(())
        })();
        log_failure(&wrapper.target, member, &result);
        match result {
            Ok(()) => S_OK,
            Err(e) => {
                state.record(&e);
                error(&e, exception)
            }
        }
    })
}

/// What `For Each` over the object goes through.
unsafe fn enumerator(this: *mut Wrapper) -> Option<IUnknown> {
    let target = &unsafe { &*this }.target;
    let raw = this.cast::<c_void>();
    let collection = unsafe { IDispatch::from_raw_borrowed(&raw) }?.clone();
    crate::enumeration::items(target.interface, target.area_view(), collection)
}

pub(crate) unsafe fn decode_slot(
    this: *mut Wrapper,
    interface: InterfaceId,
    slot: u16,
    raw: &[u64],
) -> HRESULT {
    let wrapper = unsafe { &*this };
    let state = match wrapper.state() {
        Ok(s) => s,
        Err(e) => return error(&e, ptr::null_mut()),
    };
    let Some(member) = Descriptor::get().member_by_slot(interface, slot) else {
        return E_UNEXPECTED;
    };
    // `_NewEnum` has only its result.
    if member.dispid == NEW_ENUM && let Some(items) = unsafe { enumerator(this) } {
        let place = member.params.iter().zip(raw).find(|(param, _)| param.has(ParamFlag::Retval));
        return match place {
            Some((_, &place)) if place != 0 => {
                unsafe { (place as usize as *mut *mut c_void).write(items.into_raw()) };
                S_OK
            }
            _ => E_POINTER,
        };
    }
    let result = (|| {
        let _lease = state.office.prepare(&wrapper.target, member)?;
        let _arguments = state.argument_scope();
        let mut args = Vec::new();
        let mut lcid = 0;
        let mut retval = None;
        for (param, &value) in member.params.iter().zip(raw) {
            if param.has(ParamFlag::Retval) {
                let value = value as usize;
                if value == 0 {
                    return Err(AutoError::Status(E_POINTER.0));
                }
                unsafe {
                    zero_out(value, &param.type_ref())?;
                }
                retval = Some((value, param.type_ref()));
            } else if param.has(ParamFlag::Lcid) {
                lcid = value as u32;
            } else if param.has(ParamFlag::Out) && !param.has(ParamFlag::In) {
                let value = value as usize;
                if value == 0 {
                    return Err(AutoError::Status(E_POINTER.0));
                }
                unsafe {
                    zero_out(value, &param.type_ref())?;
                }
                args.push(AutoValue::Missing);
            } else {
                let mut value = unsafe { read_abi(&state, value, &param.type_ref())? };
                drop_closing_nuls(member, &mut value);
                args.push(value);
            }
        }
        let value = state.call(
            &wrapper.target,
            &Call {
                interface,
                member,
                args,
                lcid,
            },
        )?;
        let objects = state.result_values(std::slice::from_ref(&value));
        if let Some((pointer, ty)) = retval {
            unsafe { write_abi(&objects, pointer, &ty, &value) }?;
        }
        Ok(())
    })();
    log_failure(&wrapper.target, member, &result);
    match result {
        Ok(()) => S_OK,
        Err(e) => {
            state.record(&e);
            error(&e, ptr::null_mut())
        }
    }
}

/// `value` holds the argument's bits, or for a by-value VARIANT and every pointer an address.
unsafe fn read_abi(state: &Rc<State>, value: u64, ty: &TypeRef) -> Result<AutoValue, AutoError> {
    let raw = value as usize;
    Ok(match ty.underlying() {
        TypeRef::Base(base) => match base.as_str() {
            "VARIANT" => {
                if raw == 0 {
                    return Err(AutoError::Status(E_POINTER.0));
                }
                values::from_variant(state, unsafe { &*(raw as *const VARIANT) })?
            }
            "BSTR" => unsafe { values::bstr_text(raw) },
            "I2" => AutoValue::I2(raw as i16),
            "BOOL" => AutoValue::Bool(raw as i16 != 0),
            "I4" | "INT" => AutoValue::I4(raw as i32),
            "R4" => AutoValue::R4(f32::from_bits(value as u32)),
            "R8" => AutoValue::R8(f64::from_bits(value)),
            "DATE" => AutoValue::Date(f64::from_bits(value)),
            "CY" => AutoValue::Currency(value as i64),
            _ => return values::mismatch(),
        },
        TypeRef::Pointer(inner) => {
            if raw == 0 && matches!(&*inner, TypeRef::Named(_)) {
                return Ok(AutoValue::Empty);
            }
            if raw == 0 {
                return Err(AutoError::Status(E_POINTER.0));
            }
            match &*inner {
                TypeRef::Named(_) => {
                    let raw = raw as *mut c_void;
                    let object = unsafe { IUnknown::from_raw_borrowed(&raw) }
                        .ok_or(AutoError::Status(E_POINTER.0))?
                        .cast::<IDispatch>()
                        .map_err(values::status)?;
                    state.identify(&object)?
                }
                TypeRef::Base(base) if base == "VARIANT" => {
                    values::from_variant(state, unsafe { &*(raw as *const VARIANT) })?
                }
                TypeRef::Base(base) if base == "I4" || base == "INT" => {
                    AutoValue::I4(unsafe { *(raw as *const i32) })
                }
                TypeRef::Base(base) if base == "BOOL" => {
                    AutoValue::Bool(unsafe { *(raw as *const i16) } != 0)
                }
                TypeRef::Base(base) if base == "I2" => {
                    AutoValue::I2(unsafe { *(raw as *const i16) })
                }
                TypeRef::Base(base) if base == "BSTR" => unsafe {
                    values::bstr_text(*(raw as *const usize))
                },
                TypeRef::Base(base) if base == "R4" => {
                    AutoValue::R4(unsafe { *(raw as *const f32) })
                }
                TypeRef::Base(base) if base == "R8" => {
                    AutoValue::R8(unsafe { *(raw as *const f64) })
                }
                TypeRef::Base(base) if base == "DATE" => {
                    AutoValue::Date(unsafe { *(raw as *const f64) })
                }
                TypeRef::Base(base) if base == "CY" => {
                    AutoValue::Currency(unsafe { *(raw as *const i64) })
                }
                TypeRef::Pointer(_) => unsafe { read_abi(state, *(raw as *const usize) as u64, &inner)? },
                TypeRef::SafeArray(_) => unsafe {
                    values::from_array(state, *(raw as *const *mut SAFEARRAY))?
                },
                _ => return values::mismatch(),
            }
        }
        _ => return values::mismatch(),
    })
}
fn out_type(ty: &TypeRef) -> TypeRef {
    match ty.underlying() {
        TypeRef::Pointer(inner) => *inner,
        other => other,
    }
}
unsafe fn zero_out(raw: usize, ty: &TypeRef) -> Result<(), AutoError> {
    let size = match out_type(ty) {
        TypeRef::Base(base) if base == "VARIANT" => size_of::<VARIANT>(),
        TypeRef::Base(base) if base == "BOOL" || base == "I2" => 2,
        TypeRef::Base(base) if ["I4", "INT", "R4", "ERROR"].contains(&base.as_str()) => 4,
        TypeRef::Base(base) if ["R8", "DATE", "CY"].contains(&base.as_str()) => 8,
        // A text or an object.
        _ => size_of::<usize>(),
    };
    unsafe { ptr::write_bytes(raw as *mut u8, 0, size) };
    Ok(())
}
unsafe fn write_abi(
    objects: &dyn Objects,
    raw: usize,
    ty: &TypeRef,
    value: &AutoValue,
) -> Result<(), AutoError> {
    unsafe {
        match out_type(ty) {
            TypeRef::Base(base) if base == "VARIANT" => {
                (raw as *mut VARIANT).write(values::to_variant(objects, value)?)
            }
            TypeRef::Base(base) if base == "BSTR" => {
                let AutoValue::Text(text) = value else {
                    return values::mismatch();
                };
                (raw as *mut windows::core::BSTR)
                    .write(values::bstr(text.utf16_code_units()));
            }
            TypeRef::Base(base) => match base.as_str() {
                "BOOL" => {
                    (raw as *mut i16).write(if values::number(value)? != 0.0 { -1 } else { 0 })
                }
                "I2" => (raw as *mut i16).write(values::number(value)? as i16),
                "I4" | "INT" => (raw as *mut i32).write(values::number(value)? as i32),
                "R4" => (raw as *mut f32).write(values::number(value)? as f32),
                "R8" | "DATE" => (raw as *mut f64).write(values::number(value)?),
                "CY" => {
                    let AutoValue::Currency(value) = value else {
                        return values::mismatch();
                    };
                    (raw as *mut i64).write(*value);
                }
                _ => return values::mismatch(),
            },
            TypeRef::Pointer(inner) => {
                let TypeRef::Named(name) = &*inner else {
                    return values::mismatch();
                };
                let object = values::interface_result(objects, value, name)?
                    .map_or(ptr::null_mut(), Interface::into_raw);
                (raw as *mut *mut c_void).write(object);
            }
            _ => return values::mismatch(),
        }
    }
    Ok(())
}

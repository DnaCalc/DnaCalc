//! In-process binary COM projection for Linux (SysV x86_64): raw `IUnknown`/`IDispatch`
//! pointers over the one object model, for C and C++ callers in the same process (dc-17spk.14).
//! No `oleaut32`, registry, apartments or marshalling: a wrapper is a `#[repr(C)]` block whose
//! first word is a vtable, and `IDispatch::Invoke` lowers to the same `Call` as the Windows route.
//! Early-bound vtables, events, SAFEARRAYs and foreign dispatch arguments are the remaining
//! scope of dc-17spk.14.
use crate::arguments;
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, InterfaceId, InvokeKind, Member, ObjectModel,
    ObjectRef,
};
use calc_value::ExcelText;
use std::{
    alloc::{Layout, alloc, dealloc},
    cell::Cell,
    ffi::c_void,
    ptr,
    rc::Rc,
};

const S_OK: i32 = 0;
const E_NOINTERFACE: i32 = 0x8000_4002u32 as i32;
const E_POINTER: i32 = 0x8000_4003u32 as i32;
const E_INVALIDARG: i32 = 0x8007_0057u32 as i32;
const E_UNEXPECTED: i32 = 0x8000_FFFFu32 as i32;
const E_NOTIMPL: i32 = 0x8000_4001u32 as i32;
const DISP_E_TYPEMISMATCH: i32 = 0x8002_0005u32 as i32;
const DISP_E_UNKNOWNINTERFACE: i32 = 0x8002_0001u32 as i32;
const DISP_E_MEMBERNOTFOUND: i32 = 0x8002_0003u32 as i32;
const DISP_E_PARAMNOTFOUND: i32 = 0x8002_0004u32 as i32;
const DISP_E_UNKNOWNNAME: i32 = 0x8002_0006u32 as i32;
const DISP_E_EXCEPTION: i32 = 0x8002_0009u32 as i32;
const DISP_E_BADPARAMCOUNT: i32 = 0x8002_000Eu32 as i32;
const CO_E_OBJNOTCONNECTED: i32 = 0x8004_0202u32 as i32;

const DISPATCH_METHOD: u16 = 1;
const DISPATCH_PROPERTYGET: u16 = 2;
const DISPATCH_PROPERTYPUT: u16 = 4;
const DISPATCH_PROPERTYPUTREF: u16 = 8;

const VT_EMPTY: u16 = 0;
const VT_NULL: u16 = 1;
const VT_I2: u16 = 2;
const VT_I4: u16 = 3;
const VT_R4: u16 = 4;
const VT_R8: u16 = 5;
const VT_CY: u16 = 6;
const VT_DATE: u16 = 7;
const VT_BSTR: u16 = 8;
const VT_DISPATCH: u16 = 9;
const VT_ERROR: u16 = 10;
const VT_BOOL: u16 = 11;
const VT_VARIANT: u16 = 12;
const VT_BYREF: u16 = 0x4000;

/// A GUID as COM lays it out.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}
const IID_NULL: Guid = Guid { data1: 0, data2: 0, data3: 0, data4: [0; 8] };
const IID_IUNKNOWN: Guid =
    Guid { data1: 0, data2: 0, data3: 0, data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
const IID_IDISPATCH: Guid =
    Guid { data1: 0x20400, data2: 0, data3: 0, data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };

/// `VARIANT` on x86_64: 24 bytes, the value union at offset 8.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Variant {
    pub vt: u16,
    reserved: [u16; 3],
    pub value: [u64; 2],
}
impl Variant {
    pub const EMPTY: Variant = Variant { vt: VT_EMPTY, reserved: [0; 3], value: [0; 2] };
    fn of(vt: u16, bits: u64) -> Variant {
        Variant { vt, reserved: [0; 3], value: [bits, 0] }
    }
}

/// `DISPPARAMS`.
#[repr(C)]
pub struct DispParams {
    pub rgvarg: *mut Variant,
    pub rgdispid_named_args: *mut i32,
    pub c_args: u32,
    pub c_named_args: u32,
}

/// `EXCEPINFO` on x86_64 (64 bytes).
#[repr(C)]
pub struct ExcepInfo {
    pub code: u16,
    reserved: u16,
    pub source: *mut u16,
    pub description: *mut u16,
    pub help_file: *mut u16,
    pub help_context: u32,
    pv_reserved: *mut c_void,
    deferred_fill_in: *mut c_void,
    pub scode: i32,
}

// ---- BSTR -----------------------------------------------------------------------------------
// Allocation: [u32 total][u32 pad][u32 byte length][UTF-16 units][u16 nul]; the BSTR points at the units.
const BSTR_HEADER: usize = 12;

/// Allocate a BSTR of `len` UTF-16 units (NUL-terminated), copied from `units` when non-null.
///
/// # Safety
/// `units` is null or points at `len` readable `u16`s.
pub unsafe extern "C" fn sys_alloc_string_len(units: *const u16, len: u32) -> *mut u16 {
    let total = BSTR_HEADER + len as usize * 2 + 2;
    let base = unsafe { alloc(Layout::from_size_align(total, 8).expect("bstr layout")) };
    if base.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        (base as *mut u32).write(total as u32);
        (base.add(8) as *mut u32).write(len * 2);
        let text = base.add(BSTR_HEADER) as *mut u16;
        if units.is_null() {
            ptr::write_bytes(text, 0, len as usize);
        } else {
            ptr::copy_nonoverlapping(units, text, len as usize);
        }
        text.add(len as usize).write(0);
        text
    }
}
/// Free a BSTR from [`sys_alloc_string_len`]; null is accepted.
///
/// # Safety
/// `bstr` is null or came from this module and is freed once.
pub unsafe extern "C" fn sys_free_string(bstr: *mut u16) {
    if bstr.is_null() {
        return;
    }
    let base = unsafe { (bstr as *mut u8).sub(BSTR_HEADER) };
    let total = unsafe { (base as *const u32).read() } as usize;
    unsafe { dealloc(base, Layout::from_size_align(total, 8).expect("bstr layout")) };
}
/// Length of a BSTR in UTF-16 units (0 for null).
///
/// # Safety
/// `bstr` is null or came from this module.
pub unsafe extern "C" fn sys_string_len(bstr: *const u16) -> u32 {
    if bstr.is_null() {
        return 0;
    }
    unsafe { (bstr.cast::<u8>().sub(4) as *const u32).read() / 2 }
}
/// The three BSTR functions a C client receives in place of `oleaut32`.
#[repr(C)]
pub struct Helpers {
    pub alloc_len: unsafe extern "C" fn(*const u16, u32) -> *mut u16,
    pub free: unsafe extern "C" fn(*mut u16),
    pub len: unsafe extern "C" fn(*const u16) -> u32,
}
pub const HELPERS: Helpers =
    Helpers { alloc_len: sys_alloc_string_len, free: sys_free_string, len: sys_string_len };

fn bstr_text(bstr: *const u16) -> ExcelText {
    let len = unsafe { sys_string_len(bstr) } as usize;
    let units = if len == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(bstr, len) }.to_vec() };
    ExcelText::from_utf16_code_units(units)
}

// ---- projection and wrapper -------------------------------------------------------------------

/// One runtime's projection: the model and the count of live wrappers.
pub struct SysvProjection {
    model: Rc<dyn ObjectModel>,
    live: Cell<usize>,
}

#[repr(C)]
struct Wrapper {
    vtable: *const *const c_void,
    references: Cell<u32>,
    target: ObjectRef,
    projection: Rc<SysvProjection>,
}

/// One interface's complete vtable: the seven IDispatch slots, then the described members.
pub(crate) struct SysvTable<const N: usize>(pub [*const c_void; N]);
unsafe impl<const N: usize> Sync for SysvTable<N> {}

/// An early-bound argument as the SysV ABI delivers it: one register or stack word, or a
/// by-value VARIANT passed in memory.
pub(crate) enum Raw {
    Word(usize),
    Variant(Variant),
}
fn guard(f: impl FnOnce() -> i32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(E_UNEXPECTED)
}
include!(concat!(env!("OUT_DIR"), "/sysv_vtables.rs"));

struct Table([*const c_void; 7]);
// Immutable function addresses.
unsafe impl Sync for Table {}
static TABLE: Table = Table([
    query_interface as *const c_void,
    add_ref as *const c_void,
    release as *const c_void,
    get_type_info_count as *const c_void,
    get_type_info as *const c_void,
    get_ids_of_names as *const c_void,
    invoke as *const c_void,
]);

impl SysvProjection {
    /// Project `model`.
    pub fn new(model: Rc<dyn ObjectModel>) -> Rc<SysvProjection> {
        Rc::new(SysvProjection { model, live: Cell::new(0) })
    }
    /// The Application as a raw `IDispatch*` holding one reference; the caller releases it.
    pub fn application(self: &Rc<Self>) -> *mut c_void {
        self.wrap(self.model.application())
    }
    /// Wrappers created and not yet destroyed.
    pub fn live_wrappers(&self) -> usize {
        self.live.get()
    }
    fn wrap(self: &Rc<Self>, target: ObjectRef) -> *mut c_void {
        self.live.set(self.live.get() + 1);
        Box::into_raw(Box::new(Wrapper {
            vtable: generated_sysv_vtable(target.interface).unwrap_or(&TABLE.0).as_ptr(),
            references: Cell::new(1),
            target,
            projection: self.clone(),
        })) as *mut c_void
    }
}

fn is_ours(pointer: *const c_void) -> bool {
    // Every table of ours, the plain IDispatch one and the generated early-bound ones, has this
    // Release in slot 2; a foreign object cannot.
    !pointer.is_null() && unsafe { *(*(pointer as *const *const *const c_void)).add(2) } == release as *const c_void
}

unsafe extern "C" fn query_interface(this: *mut Wrapper, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = ptr::null_mut() };
    // Beyond IUnknown and IDispatch, only a fully described interface of the object's own base
    // chain is answered (it has a generated vtable); the object keeps one identity.
    let iid = unsafe { *iid };
    let descriptor = Descriptor::get();
    let mut at = Some(unsafe { &*this }.target.interface);
    let mut described = false;
    while let Some(id) = at {
        let guid = calc_object_model::Guid::parse(&descriptor.ty(id).guid);
        described |= generated_sysv_vtable(id).is_some()
            && guid.is_some_and(|g| (g.data1, g.data2, g.data3, g.data4) == (iid.data1, iid.data2, iid.data3, iid.data4));
        at = descriptor.ty(id).base.as_deref().and_then(|base| descriptor.id(base));
    }
    if iid == IID_IUNKNOWN || iid == IID_IDISPATCH || described {
        unsafe {
            *out = this as *mut c_void;
            add_ref(this);
        }
        return S_OK;
    }
    E_NOINTERFACE
}
unsafe extern "C" fn add_ref(this: *mut Wrapper) -> u32 {
    let w = unsafe { &*this };
    w.references.set(w.references.get() + 1);
    w.references.get()
}
unsafe extern "C" fn release(this: *mut Wrapper) -> u32 {
    let w = unsafe { &*this };
    let left = w.references.get().saturating_sub(1);
    w.references.set(left);
    if left == 0 {
        let wrapper = unsafe { Box::from_raw(this) };
        wrapper.projection.model.released(&wrapper.target);
        wrapper.projection.live.set(wrapper.projection.live.get() - 1);
    }
    left
}
unsafe extern "C" fn get_type_info_count(_: *mut Wrapper, count: *mut u32) -> i32 {
    if count.is_null() {
        return E_POINTER;
    }
    unsafe { *count = 0 };
    S_OK
}
unsafe extern "C" fn get_type_info(_: *mut Wrapper, _: u32, _: u32, out: *mut *mut c_void) -> i32 {
    if !out.is_null() {
        unsafe { *out = ptr::null_mut() };
    }
    E_NOTIMPL
}

unsafe extern "C" fn get_ids_of_names(
    this: *mut Wrapper,
    iid: *const Guid,
    names: *const *const u16,
    count: u32,
    _lcid: u32,
    ids: *mut i32,
) -> i32 {
    if iid.is_null() || names.is_null() || ids.is_null() {
        return E_POINTER;
    }
    if unsafe { *iid } != IID_NULL {
        return DISP_E_UNKNOWNINTERFACE;
    }
    if count == 0 {
        return E_INVALIDARG;
    }
    let wrapper = unsafe { &*this };
    let names = unsafe { std::slice::from_raw_parts(names, count as usize) };
    let ids = unsafe { std::slice::from_raw_parts_mut(ids, count as usize) };
    ids.fill(-1);
    if names.iter().any(|n| n.is_null()) {
        return E_POINTER;
    }
    let text = |name: *const u16| {
        let mut len = 0;
        while unsafe { *name.add(len) } != 0 {
            len += 1;
        }
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name, len) })
    };
    let members = Descriptor::get().members(wrapper.target.interface);
    let first = text(names[0]);
    let Some(member) = members.iter().find(|m| m.name.eq_ignore_ascii_case(&first)) else {
        return DISP_E_UNKNOWNNAME;
    };
    ids[0] = member.dispid;
    let mut result = S_OK;
    for (name, out) in names.iter().zip(ids.iter_mut()).skip(1) {
        let wanted = text(*name);
        let found = members.iter().filter(|m| m.dispid == member.dispid).find_map(|m| {
            m.arguments()
                .position(|p| p.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&wanted)))
        });
        match found {
            Some(position) => *out = position as i32,
            None => result = DISP_E_UNKNOWNNAME,
        }
    }
    result
}

fn pick(interface: InterfaceId, dispid: i32, flags: u16) -> Option<&'static Member> {
    let d = Descriptor::get();
    [
        (DISPATCH_PROPERTYPUTREF, InvokeKind::Putref),
        (DISPATCH_PROPERTYPUT, InvokeKind::Put),
        (DISPATCH_METHOD, InvokeKind::Method),
        (DISPATCH_PROPERTYGET, InvokeKind::Get),
    ]
    .into_iter()
    .filter(|(flag, _)| flags & *flag != 0)
    .find_map(|(_, kind)| d.member_by_dispid(interface, dispid, kind))
    .or_else(|| {
        (flags & DISPATCH_PROPERTYGET != 0)
            .then(|| d.member_by_dispid(interface, dispid, InvokeKind::Method))
            .flatten()
    })
}

fn from_variant(projection: &Rc<SysvProjection>, v: &Variant) -> Result<AutoValue, AutoError> {
    let mismatch = || AutoError::Status(DISP_E_TYPEMISMATCH);
    let (vt, by_ref) = (v.vt & !VT_BYREF, v.vt & VT_BYREF != 0);
    let bits = v.value[0];
    // A by-reference scalar reads through its pointer.
    let read = |size: usize| -> Result<u64, AutoError> {
        if !by_ref {
            return Ok(bits);
        }
        let p = bits as *const u8;
        if p.is_null() {
            return Err(AutoError::Status(E_POINTER));
        }
        let mut raw = [0u8; 8];
        unsafe { ptr::copy_nonoverlapping(p, raw.as_mut_ptr(), size) };
        Ok(u64::from_le_bytes(raw))
    };
    Ok(match vt {
        VT_EMPTY => AutoValue::Empty,
        VT_NULL => AutoValue::Null,
        VT_I2 => AutoValue::I2(read(2)? as i16),
        VT_I4 => AutoValue::I4(read(4)? as i32),
        VT_R4 => AutoValue::R4(f32::from_bits(read(4)? as u32)),
        VT_R8 => AutoValue::R8(f64::from_bits(read(8)?)),
        VT_CY => AutoValue::Currency(read(8)? as i64),
        VT_DATE => AutoValue::Date(f64::from_bits(read(8)?)),
        VT_BOOL => AutoValue::Bool(read(2)? as u16 != 0),
        VT_ERROR => {
            let scode = read(4)? as u32 as i32;
            if scode == DISP_E_PARAMNOTFOUND {
                AutoValue::Missing
            } else {
                AutoValue::Error(scode & 0xFFFF)
            }
        }
        VT_BSTR => AutoValue::Text(bstr_text(read(8)? as *const u16)),
        VT_DISPATCH => {
            let p = read(8)? as *const c_void;
            if !is_ours(p) {
                // Foreign dispatch arguments need a handle table: still open in dc-17spk.14.
                return Err(mismatch());
            }
            let w = unsafe { &*(p as *const Wrapper) };
            if !Rc::ptr_eq(&w.projection, projection) {
                return Err(mismatch());
            }
            AutoValue::Object(w.target.clone())
        }
        VT_VARIANT if by_ref => {
            let inner = bits as *const Variant;
            if inner.is_null() {
                return Err(AutoError::Status(E_POINTER));
            }
            from_variant(projection, unsafe { &*inner })?
        }
        _ => return Err(mismatch()),
    })
}

fn to_variant(projection: &Rc<SysvProjection>, value: AutoValue) -> Result<Variant, AutoError> {
    Ok(match value {
        AutoValue::Empty => Variant::EMPTY,
        AutoValue::Null => Variant::of(VT_NULL, 0),
        AutoValue::Missing => Variant::of(VT_ERROR, DISP_E_PARAMNOTFOUND as u32 as u64),
        AutoValue::Bool(b) => Variant::of(VT_BOOL, if b { 0xFFFF } else { 0 }),
        AutoValue::I2(n) => Variant::of(VT_I2, n as u16 as u64),
        AutoValue::I4(n) => Variant::of(VT_I4, n as u32 as u64),
        AutoValue::R4(n) => Variant::of(VT_R4, n.to_bits() as u64),
        AutoValue::R8(n) => Variant::of(VT_R8, n.to_bits()),
        AutoValue::Currency(n) => Variant::of(VT_CY, n as u64),
        AutoValue::Date(n) => Variant::of(VT_DATE, n.to_bits()),
        AutoValue::Error(n) => Variant::of(VT_ERROR, AutoValue::scode(n) as u32 as u64),
        AutoValue::Text(t) => {
            let units = t.utf16_code_units();
            let bstr = unsafe { sys_alloc_string_len(units.as_ptr(), units.len() as u32) };
            Variant::of(VT_BSTR, bstr as u64)
        }
        AutoValue::Object(target) => Variant::of(VT_DISPATCH, projection.wrap(target) as u64),
        // SAFEARRAY projection and foreign handles are the remaining scope of dc-17spk.14.
        AutoValue::Array(_) | AutoValue::Foreign(_) => return Err(AutoError::Status(DISP_E_TYPEMISMATCH)),
    })
}

unsafe fn free_variant(v: &mut Variant, projection: &Rc<SysvProjection>) {
    let _ = projection;
    match v.vt {
        VT_BSTR => unsafe { sys_free_string(v.value[0] as *mut u16) },
        VT_DISPATCH if is_ours(v.value[0] as *const c_void) => {
            let p = v.value[0] as *mut Wrapper;
            unsafe { release(p) };
        }
        _ => {}
    }
    *v = Variant::EMPTY;
}

/// Fill EXCEPINFO and choose the HRESULT for `error`, as the Windows route does.
fn fail(error: &AutoError, exception: *mut ExcepInfo) -> i32 {
    let number = error.number();
    let code = match error {
        AutoError::Status(code) => return *code,
        AutoError::Disconnected => return CO_E_OBJNOTCONNECTED,
        AutoError::Excel { number, .. } if *number < 0 => *number,
        _ => (0x800A_0000u32 | (number as u32 & 0xFFFF)) as i32,
    };
    if exception.is_null() {
        return code;
    }
    let bstr = |s: &str| {
        let units: Vec<u16> = s.encode_utf16().collect();
        unsafe { sys_alloc_string_len(units.as_ptr(), units.len() as u32) }
    };
    unsafe {
        exception.write(ExcepInfo {
            code: 0,
            reserved: 0,
            source: bstr("DNA Calc"),
            description: bstr(&error.description()),
            help_file: ptr::null_mut(),
            help_context: 0,
            pv_reserved: ptr::null_mut(),
            deferred_fill_in: ptr::null_mut(),
            scode: code,
        });
    }
    DISP_E_EXCEPTION
}

unsafe extern "C" fn invoke(
    this: *mut Wrapper,
    dispid: i32,
    iid: *const Guid,
    lcid: u32,
    flags: u16,
    params: *const DispParams,
    output: *mut Variant,
    exception: *mut ExcepInfo,
    arg_error: *mut u32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        invoke_inner(this, dispid, iid, lcid, flags, params, output, exception, arg_error)
    }))
    .unwrap_or(E_UNEXPECTED)
}

#[allow(clippy::too_many_arguments)]
unsafe fn invoke_inner(
    this: *mut Wrapper,
    dispid: i32,
    iid: *const Guid,
    lcid: u32,
    flags: u16,
    params: *const DispParams,
    output: *mut Variant,
    exception: *mut ExcepInfo,
    arg_error: *mut u32,
) -> i32 {
    if !output.is_null() {
        unsafe { output.write(Variant::EMPTY) };
    }
    if !arg_error.is_null() {
        unsafe { *arg_error = 0 };
    }
    if iid.is_null() || params.is_null() {
        return E_POINTER;
    }
    if unsafe { *iid } != IID_NULL {
        return DISP_E_UNKNOWNINTERFACE;
    }
    let wrapper = unsafe { &*this };
    let projection = &wrapper.projection;
    let interface = wrapper.target.interface;
    let Some(member) = pick(interface, dispid, flags) else {
        let assigns = flags & (DISPATCH_PROPERTYPUT | DISPATCH_PROPERTYPUTREF) != 0;
        if assigns && pick(interface, dispid, DISPATCH_PROPERTYGET).is_some() {
            return DISP_E_BADPARAMCOUNT;
        }
        return DISP_E_MEMBERNOTFOUND;
    };
    let result = (|| {
        let params = unsafe { &*params };
        if params.c_named_args > params.c_args || params.c_args as usize > member.arguments().count() {
            return Err(AutoError::Status(DISP_E_BADPARAMCOUNT));
        }
        if (params.c_args > 0 && params.rgvarg.is_null())
            || (params.c_named_args > 0 && params.rgdispid_named_args.is_null())
        {
            return Err(AutoError::Status(E_POINTER));
        }
        let declared = member.arguments().count();
        let raw: &[Variant] = if params.c_args == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(params.rgvarg, params.c_args as usize) }
        };
        let named: &[i32] = if params.c_named_args == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(params.rgdispid_named_args, params.c_named_args as usize) }
        };
        let slots = arguments::bind(member, raw.len(), named).map_err(|e| {
            if !arg_error.is_null() {
                unsafe { *arg_error = e.argument as u32 };
            }
            AutoError::Status(e.code)
        })?;
        let mut args = vec![AutoValue::Missing; declared];
        for (index, (&slot, value)) in slots.iter().zip(raw).enumerate() {
            if !arg_error.is_null() {
                unsafe { *arg_error = index as u32 };
            }
            args[slot] = from_variant(projection, value)?;
        }
        let value = projection.model.invoke(&wrapper.target, &Call { interface, member, args, lcid })?;
        // An object result is one acquisition: release it when it cannot reach the caller.
        if output.is_null() {
            if let AutoValue::Object(object) = &value {
                projection.model.released(object);
            }
            return Ok(());
        }
        let variant = match to_variant(projection, value.clone()) {
            Ok(v) => v,
            Err(e) => {
                if let AutoValue::Object(object) = &value {
                    projection.model.released(object);
                }
                return Err(e);
            }
        };
        unsafe { output.write(variant) };
        Ok(())
    })();
    match result {
        Ok(()) => S_OK,
        Err(e) => {
            projection.model.record_refusal(&e);
            fail(&e, exception)
        }
    }
}

/// Number of an `AutoValue` the way a by-reference scalar out parameter takes it.
fn number(value: &AutoValue) -> Result<f64, AutoError> {
    Ok(match value {
        AutoValue::Bool(b) => f64::from(*b as u8),
        AutoValue::I2(n) => f64::from(*n),
        AutoValue::I4(n) => f64::from(*n),
        AutoValue::R4(n) => f64::from(*n),
        AutoValue::R8(n) | AutoValue::Date(n) => *n,
        _ => return Err(AutoError::Status(DISP_E_TYPEMISMATCH)),
    })
}

unsafe fn read_abi(
    projection: &Rc<SysvProjection>,
    raw: &Raw,
    ty: &calc_object_model::descriptor::TypeRef,
) -> Result<AutoValue, AutoError> {
    use calc_object_model::descriptor::TypeRef;
    let mismatch = || AutoError::Status(DISP_E_TYPEMISMATCH);
    let null = || AutoError::Status(E_POINTER);
    let (Raw::Word(word), ty) = (raw, ty.underlying()) else {
        let Raw::Variant(v) = raw else { unreachable!() };
        return from_variant(projection, v);
    };
    let word = *word;
    Ok(match ty {
        TypeRef::Base(base) => match base.as_str() {
            "VARIANT" => {
                if word == 0 {
                    return Err(null());
                }
                from_variant(projection, unsafe { &*(word as *const Variant) })?
            }
            "BSTR" => AutoValue::Text(bstr_text(word as *const u16)),
            "I2" => AutoValue::I2(word as i16),
            "BOOL" => AutoValue::Bool(word as i16 != 0),
            "I4" | "INT" => AutoValue::I4(word as i32),
            "R4" => AutoValue::R4(f32::from_bits(word as u32)),
            "R8" => AutoValue::R8(f64::from_bits(word as u64)),
            "DATE" => AutoValue::Date(f64::from_bits(word as u64)),
            "CY" => AutoValue::Currency(word as i64),
            _ => return Err(mismatch()),
        },
        TypeRef::Pointer(inner) => {
            if word == 0 && matches!(&*inner, TypeRef::Named(_)) {
                return Ok(AutoValue::Empty);
            }
            if word == 0 {
                return Err(null());
            }
            match &*inner {
                TypeRef::Named(_) => {
                    if !is_ours(word as *const c_void) {
                        return Err(mismatch());
                    }
                    let w = unsafe { &*(word as *const Wrapper) };
                    if !Rc::ptr_eq(&w.projection, projection) {
                        return Err(mismatch());
                    }
                    AutoValue::Object(w.target.clone())
                }
                TypeRef::Base(base) => unsafe {
                    match base.as_str() {
                        "VARIANT" => from_variant(projection, &*(word as *const Variant))?,
                        "I4" | "INT" => AutoValue::I4(*(word as *const i32)),
                        "BOOL" => AutoValue::Bool(*(word as *const i16) != 0),
                        "I2" => AutoValue::I2(*(word as *const i16)),
                        "BSTR" => AutoValue::Text(bstr_text(*(word as *const *const u16))),
                        "R4" => AutoValue::R4(*(word as *const f32)),
                        "R8" => AutoValue::R8(*(word as *const f64)),
                        "DATE" => AutoValue::Date(*(word as *const f64)),
                        "CY" => AutoValue::Currency(*(word as *const i64)),
                        _ => return Err(mismatch()),
                    }
                },
                _ => return Err(mismatch()),
            }
        }
        _ => return Err(mismatch()),
    })
}

fn out_type(ty: &calc_object_model::descriptor::TypeRef) -> calc_object_model::descriptor::TypeRef {
    use calc_object_model::descriptor::TypeRef;
    match ty.underlying() {
        TypeRef::Pointer(inner) => *inner,
        other => other,
    }
}
unsafe fn zero_out(raw: usize, ty: &calc_object_model::descriptor::TypeRef) {
    use calc_object_model::descriptor::TypeRef;
    let size = match out_type(ty) {
        TypeRef::Base(base) if base == "VARIANT" => size_of::<Variant>(),
        TypeRef::Base(base) if base == "BOOL" || base == "I2" => 2,
        TypeRef::Base(base) if ["I4", "INT", "R4", "ERROR"].contains(&base.as_str()) => 4,
        _ => 8,
    };
    unsafe { ptr::write_bytes(raw as *mut u8, 0, size) };
}
unsafe fn write_abi(
    projection: &Rc<SysvProjection>,
    raw: usize,
    ty: &calc_object_model::descriptor::TypeRef,
    value: AutoValue,
) -> Result<(), AutoError> {
    use calc_object_model::descriptor::TypeRef;
    let mismatch = || AutoError::Status(DISP_E_TYPEMISMATCH);
    unsafe {
        match out_type(ty) {
            TypeRef::Base(base) if base == "VARIANT" => (raw as *mut Variant).write(to_variant(projection, value)?),
            TypeRef::Base(base) if base == "BSTR" => {
                let AutoValue::Text(text) = &value else { return Err(mismatch()) };
                let units = text.utf16_code_units();
                (raw as *mut *mut u16).write(sys_alloc_string_len(units.as_ptr(), units.len() as u32));
            }
            TypeRef::Base(base) => match base.as_str() {
                "BOOL" => (raw as *mut i16).write(if number(&value)? != 0.0 { -1 } else { 0 }),
                "I2" => (raw as *mut i16).write(number(&value)? as i16),
                "I4" | "INT" => (raw as *mut i32).write(number(&value)? as i32),
                "R4" => (raw as *mut f32).write(number(&value)? as f32),
                "R8" | "DATE" => (raw as *mut f64).write(number(&value)?),
                "CY" => {
                    let AutoValue::Currency(c) = value else { return Err(mismatch()) };
                    (raw as *mut i64).write(c);
                }
                _ => return Err(mismatch()),
            },
            TypeRef::Pointer(inner) if matches!(&*inner, TypeRef::Named(_)) => {
                let object = match value {
                    AutoValue::Object(target) => projection.wrap(target),
                    AutoValue::Empty | AutoValue::Null => ptr::null_mut(),
                    _ => return Err(mismatch()),
                };
                (raw as *mut *mut c_void).write(object);
            }
            _ => return Err(mismatch()),
        }
    }
    Ok(())
}

/// Decode one early-bound slot into the same `Call` that `Invoke` builds.
unsafe fn decode_slot(this: *mut Wrapper, interface: InterfaceId, slot: u16, raw: &[Raw]) -> i32 {
    use calc_object_model::ParamFlag;
    let wrapper = unsafe { &*this };
    let projection = &wrapper.projection;
    let Some(member) = Descriptor::get().member_by_slot(interface, slot) else {
        return E_UNEXPECTED;
    };
    let result = (|| {
        let mut args = Vec::new();
        let mut lcid = 0;
        let mut retval = None;
        for (param, value) in member.params.iter().zip(raw) {
            let word = match value {
                Raw::Word(w) => *w,
                Raw::Variant(_) => 0,
            };
            let ty = param.type_ref();
            if param.has(ParamFlag::Retval) {
                if word == 0 {
                    return Err(AutoError::Status(E_POINTER));
                }
                unsafe { zero_out(word, &ty) };
                retval = Some((word, ty));
            } else if param.has(ParamFlag::Lcid) {
                lcid = word as u32;
            } else if param.has(ParamFlag::Out) && !param.has(ParamFlag::In) {
                if word == 0 {
                    return Err(AutoError::Status(E_POINTER));
                }
                unsafe { zero_out(word, &ty) };
                args.push(AutoValue::Missing);
            } else {
                args.push(unsafe { read_abi(projection, value, &ty)? });
            }
        }
        let value = projection.model.invoke(&wrapper.target, &Call { interface, member, args, lcid })?;
        match retval {
            Some((pointer, ty)) => {
                let object = if let AutoValue::Object(o) = &value { Some(o.clone()) } else { None };
                if let Err(e) = unsafe { write_abi(projection, pointer, &ty, value) } {
                    if let Some(o) = object {
                        projection.model.released(&o);
                    }
                    return Err(e);
                }
            }
            None => {
                if let AutoValue::Object(o) = &value {
                    projection.model.released(o);
                }
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => S_OK,
        Err(e) => {
            projection.model.record_refusal(&e);
            fail(&e, ptr::null_mut())
        }
    }
}

/// Release a `Variant` a call returned (BSTR freed, wrapper released).
///
/// # Safety
/// `variant` was produced by this projection and is not used afterwards.
pub unsafe fn clear_variant(projection: &Rc<SysvProjection>, variant: &mut Variant) {
    unsafe { free_variant(variant, projection) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_object_model::profile::{ApplicationHost, values_only::ValuesOnly};
    use std::process::Command;

    struct Host;
    impl ApplicationHost for Host {
        fn hwnd(&self) -> isize {
            7
        }
        fn run(&self, name: &str, args: &[AutoValue]) -> Result<AutoValue, AutoError> {
            assert_eq!(name, "Macro");
            // Arg30 is the 30th argument after the macro name; the 29 before it arrive Missing.
            assert!(matches!(args.last(), Some(AutoValue::I4(7))));
            Ok(AutoValue::R8(args.len() as f64))
        }
        fn events_enabled(&self) -> bool {
            true
        }
        fn set_events_enabled(&self, _: bool) {}
    }

    fn projection() -> Rc<SysvProjection> {
        SysvProjection::new(Rc::new(ValuesOnly::new(Host)))
    }

    unsafe extern "C" {
        fn dlopen(file: *const std::ffi::c_char, flags: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
    }

    /// Compile the C client with gcc and load it, so the calls cross a real C ABI boundary.
    fn client() -> *mut c_void {
        let dir = std::env::temp_dir().join(format!("calc-com-host-sysv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let object = dir.join("client.so");
        let source = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sysv/client.c");
        let status = Command::new("gcc")
            .args(["-shared", "-fPIC", "-O1", "-Wall", "-Werror", "-o"])
            .arg(&object)
            .arg(source)
            .status()
            .expect("gcc");
        assert!(status.success());
        let path = std::ffi::CString::new(object.to_str().unwrap()).unwrap();
        let handle = unsafe { dlopen(path.as_ptr(), 2) };
        assert!(!handle.is_null());
        handle
    }
    fn symbol(handle: *mut c_void, name: &str) -> *mut c_void {
        let name = std::ffi::CString::new(name).unwrap();
        let p = unsafe { dlsym(handle, name.as_ptr()) };
        assert!(!p.is_null());
        p
    }

    /// Native-only: a gcc-compiled C client calls the Linux SysV binary COM projection.
    #[test]
    fn c_client_reads_application_version_and_leaks_no_wrapper() {
        let projection = projection();
        let handle = client();
        let get_version: unsafe extern "C" fn(*mut c_void, *const Helpers, *mut u16, *mut u32) -> i32 =
            unsafe { std::mem::transmute(symbol(handle, "client_get_version")) };
        let app = projection.application();
        assert_eq!(projection.live_wrappers(), 1);
        let mut out = [0u16; 16];
        let mut len = 0u32;
        assert_eq!(unsafe { get_version(app, &HELPERS, out.as_mut_ptr(), &mut len) }, 0);
        assert_eq!(String::from_utf16_lossy(&out[..len as usize]), "16.0");
        unsafe { release(app as *mut Wrapper) };
        assert_eq!(projection.live_wrappers(), 0);
    }

    /// Native-only: object results are wrappers with their own reference count.
    #[test]
    fn object_results_are_wrappers_that_release_cleanly() {
        let projection = projection();
        let handle = client();
        let parent: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32 =
            unsafe { std::mem::transmute(symbol(handle, "client_get_parent_app")) };
        let app = projection.application();
        let mut other = ptr::null_mut();
        assert_eq!(unsafe { parent(app, &mut other) }, 0);
        assert_eq!(projection.live_wrappers(), 2);
        assert!(is_ours(other));
        unsafe {
            assert_eq!(add_ref(other as *mut Wrapper), 2);
            assert_eq!(release(other as *mut Wrapper), 1);
            release(other as *mut Wrapper);
            release(app as *mut Wrapper);
        }
        assert_eq!(projection.live_wrappers(), 0);
    }

    /// Native-only: a refused member reaches C as DISP_E_EXCEPTION with an EXCEPINFO scode.
    #[test]
    fn refusal_arrives_as_exception_with_excel_scode() {
        let projection = projection();
        let handle = client();
        let range: unsafe extern "C" fn(*mut c_void, *const Helpers, *mut i32) -> i32 =
            unsafe { std::mem::transmute(symbol(handle, "client_range_hr")) };
        let app = projection.application();
        let mut scode = 0;
        let hr = unsafe { range(app, &HELPERS, &mut scode) };
        assert_eq!(hr, DISP_E_EXCEPTION);
        assert_eq!(scode, (0x800A_0000u32 | 1004) as i32);
        unsafe { release(app as *mut Wrapper) };
        assert_eq!(projection.live_wrappers(), 0);
    }

    /// Native-only: QueryInterface answers IUnknown and IDispatch, and nothing undescribed.
    #[test]
    fn query_interface_answers_only_what_it_projects() {
        let projection = projection();
        let app = projection.application() as *mut Wrapper;
        let mut out = ptr::null_mut();
        unsafe {
            assert_eq!(query_interface(app, &IID_IDISPATCH, &mut out), S_OK);
            assert_eq!(out, app as *mut c_void);
            release(app);
            let bogus = Guid { data1: 1, ..IID_NULL };
            assert_eq!(query_interface(app, &bogus, &mut out), E_NOINTERFACE);
            assert!(out.is_null());
            release(app);
        }
        assert_eq!(projection.live_wrappers(), 0);
    }

    /// Native-only: BSTR helpers keep length and units, including an unpaired surrogate.
    #[test]
    fn bstr_keeps_length_and_unpaired_surrogates() {
        let units = [0x41u16, 0xD800, 0x42];
        let b = unsafe { sys_alloc_string_len(units.as_ptr(), 3) };
        assert_eq!(unsafe { sys_string_len(b) }, 3);
        assert_eq!(bstr_text(b).utf16_code_units(), &units);
        assert_eq!(unsafe { *b.add(3) }, 0);
        unsafe { sys_free_string(b) };
        assert_eq!(std::mem::size_of::<Variant>(), 24);
        assert_eq!(std::mem::size_of::<ExcepInfo>(), 64);
    }

    fn guid_of(name: &str) -> Guid {
        let d = Descriptor::get();
        let g = calc_object_model::Guid::parse(&d.ty(d.id(name).unwrap()).guid).unwrap();
        Guid { data1: g.data1, data2: g.data2, data3: g.data3, data4: g.data4 }
    }
    fn slot_of(interface: &str, member: &str, kind: InvokeKind) -> i32 {
        let d = Descriptor::get();
        i32::from(d.member(d.id(interface).unwrap(), member, kind).unwrap().slot.unwrap())
    }

    /// Native-only: a C client queries `_Application` and calls get_Version and Run (31 by-value
    /// VARIANTs, on the stack) through the generated SysV vtable thunks, then releases everything.
    #[test]
    fn c_client_calls_early_bound_application_slots() {
        let projection = projection();
        let handle = client();
        let query: unsafe extern "C" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            unsafe { std::mem::transmute(symbol(handle, "client_query")) };
        let version: unsafe extern "C" fn(*mut c_void, i32, *const Helpers, *mut u16, *mut u32) -> i32 =
            unsafe { std::mem::transmute(symbol(handle, "client_early_version")) };
        let run: unsafe extern "C" fn(*mut c_void, i32, *const Helpers, *mut f64) -> i32 =
            unsafe { std::mem::transmute(symbol(handle, "client_early_run")) };
        let app = projection.application();
        let iid = guid_of("_Application");
        let mut early = ptr::null_mut();
        assert_eq!(unsafe { query(app, &iid, &mut early) }, 0);
        assert_eq!(early, app, "one identity");
        let mut out = [0u16; 16];
        let mut len = 0;
        let slot = slot_of("_Application", "Version", InvokeKind::Get);
        assert_eq!(unsafe { version(early, slot, &HELPERS, out.as_mut_ptr(), &mut len) }, 0);
        assert_eq!(String::from_utf16_lossy(&out[..len as usize]), "16.0");
        let mut result = 0.0;
        let slot = slot_of("_Application", "Run", InvokeKind::Method);
        assert_eq!(unsafe { run(early, slot, &HELPERS, &mut result) }, 0);
        assert_eq!(result, 30.0);
        unsafe {
            release(early as *mut Wrapper);
            release(app as *mut Wrapper);
        }
        assert_eq!(projection.live_wrappers(), 0);
    }
}

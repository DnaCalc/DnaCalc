//! In-process binary COM projection for Linux (SysV x86_64): raw `IUnknown`/`IDispatch`
//! pointers over the one object model, for C and C++ callers in the same process (dc-17spk.14).
//! No `oleaut32`, registry, apartments or marshalling: a wrapper is a `#[repr(C)]` block whose
//! first word is a vtable, and `IDispatch::Invoke` lowers to the same `Call` as the Windows route.
//! Early-bound vtables, events, SAFEARRAYs and foreign dispatch arguments are the remaining
//! scope of dc-17spk.14.
use crate::arguments;
use calc_object_model::{
    AutoError, AutoValue, Call, ClassEntry, ClassTable, Descriptor, InterfaceId, InvokeKind, Member, ObjectModel,
    ObjectRef,
};
use calc_value::ExcelText;
use std::{
    alloc::{Layout, alloc, dealloc},
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    ptr,
    rc::Rc,
};

const S_OK: i32 = 0;
const REGDB_E_CLASSNOTREG: i32 = 0x8004_0154u32 as i32;
const CLASS_E_NOAGGREGATION: i32 = 0x8004_0110u32 as i32;
const E_NOINTERFACE: i32 = 0x8000_4002u32 as i32;
const E_POINTER: i32 = 0x8000_4003u32 as i32;
const E_OUTOFMEMORY: i32 = 0x8007_000E_u32 as i32;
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
const CO_E_OBJNOTCONNECTED: i32 = 0x8004_01FDu32 as i32;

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
const VT_ARRAY: u16 = 0x2000;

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
const IID_ICONNECTIONPOINTCONTAINER: Guid = Guid {
    data1: 0xB196B284,
    data2: 0xBAB4,
    data3: 0x101A,
    data4: [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
};
const CONNECT_E_NOCONNECTION: i32 = 0x8004_0200u32 as i32;
const CONNECT_E_CANNOTCONNECT: i32 = 0x8004_0202u32 as i32;
const CONNECT_E_ADVISELIMIT: i32 = 0x8004_0201u32 as i32;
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

/// `SAFEARRAY` on x86_64: a 24-byte header, then one bound per dimension (the last dimension's
/// bound first, as OLE Automation stores them). Elements are `VARIANT`s, first dimension fastest.
#[repr(C)]
pub struct SafeArray {
    pub dims: u16,
    pub features: u16,
    pub element_size: u32,
    pub locks: u32,
    pub data: *mut Variant,
    // `dims` bounds follow.
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SafeArrayBound {
    pub elements: u32,
    pub lower: i32,
}
const FADF_HAVEVARTYPE_VARIANT: u16 = 0x80 | 0x800;

impl SafeArray {
    fn bounds(&self) -> &[SafeArrayBound] {
        unsafe {
            std::slice::from_raw_parts((self as *const SafeArray).add(1).cast::<SafeArrayBound>(), self.dims as usize)
        }
    }
}
fn sa_layout(dims: usize) -> Layout {
    Layout::from_size_align(size_of::<SafeArray>() + dims * size_of::<SafeArrayBound>(), 8).expect("safearray layout")
}
fn sa_data_layout(count: usize) -> Layout {
    let size = count.checked_mul(size_of::<Variant>()).unwrap_or(usize::MAX);
    Layout::from_size_align(size.max(8), 8).expect("safearray data layout")
}
/// Memory for `layout`; without any the program ends, as everywhere in Rust.
fn memory(layout: Layout) -> *mut u8 {
    let made = unsafe { alloc(layout) };
    if made.is_null() {
        std::alloc::handle_alloc_error(layout);
    }
    made
}
/// Build a `SAFEARRAY(VARIANT)` of the given bounds (first dimension first) and elements in
/// storage order (first dimension fastest). Takes ownership of the element variants.
fn sa_create(bounds: &[(u32, i32)], elements: Vec<Variant>) -> *mut SafeArray {
    let count: usize = bounds.iter().map(|b| b.0 as usize).product();
    assert_eq!(count, elements.len());
    unsafe {
        let header = memory(sa_layout(bounds.len())) as *mut SafeArray;
        let data = memory(sa_data_layout(count)) as *mut Variant;
        ptr::copy_nonoverlapping(elements.as_ptr(), data, count);
        header.write(SafeArray {
            dims: bounds.len() as u16,
            features: FADF_HAVEVARTYPE_VARIANT,
            element_size: size_of::<Variant>() as u32,
            locks: 0,
            data,
        });
        let out = header.add(1).cast::<SafeArrayBound>();
        for (i, (n, lower)) in bounds.iter().rev().enumerate() {
            out.add(i).write(SafeArrayBound { elements: *n, lower: *lower });
        }
        header
    }
}
/// Destroy a `SAFEARRAY(VARIANT)` from this module, clearing its elements. Null is accepted.
///
/// # Safety
/// `array` is null or came from this module and is destroyed once.
pub unsafe extern "C" fn sys_safe_array_destroy(array: *mut SafeArray) {
    if array.is_null() {
        return;
    }
    let a = unsafe { &*array };
    let count: usize = a.bounds().iter().map(|b| b.elements as usize).product();
    for i in 0..count {
        unsafe { clear_element(&mut *a.data.add(i)) };
    }
    unsafe {
        dealloc(a.data.cast(), sa_data_layout(count));
        dealloc(array.cast(), sa_layout(a.dims as usize));
    }
}
/// Element cleanup without a projection: strings, wrappers and nested arrays.
unsafe fn clear_element(v: &mut Variant) {
    match v.vt {
        VT_BSTR => unsafe { sys_free_string(v.value[0] as *mut u16) },
        VT_DISPATCH | VT_UNKNOWN if v.value[0] != 0 => unsafe {
            // Ours or the client's own object: either way the variant owns one reference.
            release_foreign(v.value[0] as *mut c_void);
        },
        vt if vt == VT_ARRAY | VT_VARIANT => unsafe { sys_safe_array_destroy(v.value[0] as *mut SafeArray) },
        _ => {}
    }
    *v = Variant::EMPTY;
}

fn variant_array(projection: &Rc<SysvProjection>, pointer: *const SafeArray) -> Result<AutoValue, AutoError> {
    let mismatch = || AutoError::Status(DISP_E_TYPEMISMATCH);
    if pointer.is_null() {
        return Err(mismatch());
    }
    let a = unsafe { &*pointer };
    if a.features & 0x800 == 0 || a.element_size as usize != size_of::<Variant>() {
        return Err(AutoError::not_modelled("Automation SAFEARRAY element type (E11)", "dc-1nbp.6"));
    }
    // Public dimension 1 is the last stored bound.
    let b = a.bounds();
    let count = b.iter().try_fold(1usize, |count, bound| count.checked_mul(bound.elements as usize));
    if count.is_none_or(|count| count > isize::MAX as usize / size_of::<Variant>() || count > 0 && a.data.is_null()) {
        return Err(AutoError::Status(DISP_E_TYPEMISMATCH));
    }
    let element = |index: usize| from_variant(projection, unsafe { &*a.data.add(index) });
    match a.dims {
        1 => {
            let values = (0..b[0].elements as usize).map(element).collect::<Result<Vec<_>, _>>()?;
            Ok(AutoValue::Array(Box::new(calc_object_model::AutoArray::vector(b[0].lower, values))))
        }
        2 => {
            let (rows, columns) = (b[1].elements as usize, b[0].elements as usize);
            let mut values = Vec::new();
            values.try_reserve_exact(rows * columns).map_err(|_| AutoError::Status(E_OUTOFMEMORY))?;
            for row in 0..rows {
                for column in 0..columns {
                    values.push(element(row + column * rows)?);
                }
            }
            Ok(AutoValue::Array(Box::new(calc_object_model::AutoArray::matrix(
                rows as u32,
                columns as u32,
                (b[1].lower, b[0].lower),
                values,
            ))))
        }
        _ => Err(AutoError::not_modelled("Automation SAFEARRAY rank (E11)", "dc-1nbp.6")),
    }
}
/// Lets go of the objects that a result holds and nobody gets.
fn release_result(projection: &SysvProjection, value: &AutoValue) {
    match value {
        AutoValue::Object(object) => projection.model.released(object),
        AutoValue::Array(array) => array.values.iter().for_each(|value| release_result(projection, value)),
        _ => {}
    }
}
/// The objects of `array` go into the result, or are let go of when it cannot be made.
fn array_variant(projection: &Rc<SysvProjection>, array: &calc_object_model::AutoArray) -> Result<Variant, AutoError> {
    use calc_object_model::AutoArrayShape::*;
    // Row-major in the model; column-major in the SAFEARRAY.
    let (order, bounds): (Vec<usize>, _) = match array.shape {
        Vector { lower } => ((0..array.values.len()).collect(), vec![(array.values.len() as u32, lower)]),
        Matrix { rows, columns, lower } => {
            let columns_first = (0..columns as usize).flat_map(|column| (0..rows as usize).map(move |row| row * columns as usize + column));
            (columns_first.collect(), vec![(rows, lower.0), (columns, lower.1)])
        }
    };
    let mut elements = Vec::with_capacity(order.len());
    for (done, at) in order.iter().enumerate() {
        match to_variant(projection, array.values[*at].clone()) {
            Ok(element) => elements.push(element),
            Err(why) => {
                elements.iter_mut().for_each(|element| unsafe { clear_element(element) });
                order[done + 1..].iter().for_each(|at| release_result(projection, &array.values[*at]));
                return Err(why);
            }
        }
    }
    let pointer = sa_create(&bounds, elements);
    Ok(Variant::of(VT_ARRAY | VT_VARIANT, pointer as u64))
}

// ---- BSTR -----------------------------------------------------------------------------------
// Allocation: [u32 total][u32 pad][u32 byte length][UTF-16 units][u16 nul]; the BSTR points at the units.
const BSTR_HEADER: usize = 12;

/// Allocate a BSTR of `len` UTF-16 units (NUL-terminated), copied from `units` when non-null.
///
/// # Safety
/// `units` is null or points at `len` readable `u16`s.
pub unsafe extern "C" fn sys_alloc_string_len(units: *const u16, len: u32) -> *mut u16 {
    // The length in bytes, and that of the whole, are 32 bits.
    if len > (u32::MAX - BSTR_HEADER as u32 - 2) / 2 {
        return ptr::null_mut();
    }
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
/// The BSTR and SAFEARRAY functions a C client receives in place of `oleaut32`.
#[repr(C)]
pub struct Helpers {
    pub alloc_len: unsafe extern "C" fn(*const u16, u32) -> *mut u16,
    pub free: unsafe extern "C" fn(*mut u16),
    pub len: unsafe extern "C" fn(*const u16) -> u32,
    pub safe_array_destroy: unsafe extern "C" fn(*mut SafeArray),
}
pub const HELPERS: Helpers = Helpers {
    alloc_len: sys_alloc_string_len,
    free: sys_free_string,
    len: sys_string_len,
    safe_array_destroy: sys_safe_array_destroy,
};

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
    me: std::rc::Weak<SysvProjection>,
    connections: RefCell<HashMap<(ObjectRef, InterfaceId), Subscriptions>>,
    // A client's own IDispatch passed as an argument, held (AddRef'd) for the call that carries it.
    foreign: RefCell<HashMap<u64, *mut c_void>>,
    next_foreign: Cell<u64>,
    // CLSID/ProgID -> class factory: the one table CreateObject, New and native callers share.
    classes: ClassTable,
}
/// Releases the foreign objects a call received once the call is over.
struct ArgScope<'a> {
    projection: &'a SysvProjection,
    first: u64,
}
impl Drop for ArgScope<'_> {
    fn drop(&mut self) {
        let keys: Vec<u64> = self.projection.foreign.borrow().keys().copied().filter(|k| *k >= self.first).collect();
        for key in keys {
            let held = self.projection.foreign.borrow_mut().remove(&key);
            if let Some(object) = held {
                unsafe { release_foreign(object) };
            }
        }
    }
}
#[derive(Default)]
struct Subscriptions {
    next: u32,
    // Each sink holds one reference from Advise until Unadvise or the projection's drop.
    sinks: BTreeMap<u32, *mut c_void>,
}

#[repr(C)]
struct Wrapper {
    vtable: *const *const c_void,
    references: Cell<u32>,
    target: ObjectRef,
    projection: Rc<SysvProjection>,
    container: TearOff,
}
/// The `IConnectionPointContainer` identity of a wrapper: same object, own vtable.
#[repr(C)]
struct TearOff {
    vtable: *const *const c_void,
    owner: *mut Wrapper,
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
/// The getter `D` where it returns its object directly: null for none, as there is no place for an error.
unsafe extern "C" fn sdirect<const D: i32>(this: *mut Wrapper) -> *mut c_void {
    let mut result = Variant::EMPTY;
    let none = DispParams { rgvarg: ptr::null_mut(), rgdispid_named_args: ptr::null_mut(), c_args: 0, c_named_args: 0 };
    let status = unsafe { invoke(this, D, &IID_NULL, 0, DISPATCH_PROPERTYGET, &none, &mut result, ptr::null_mut(), ptr::null_mut()) };
    if status == S_OK && result.vt == VT_DISPATCH {
        return result.value[0] as *mut c_void;
    }
    unsafe { clear_element(&mut result) };
    ptr::null_mut()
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
        SysvProjection::with_classes(model, ClassTable::standard())
    }
    /// Project `model`, activating classes through `classes`.
    pub fn with_classes(model: Rc<dyn ObjectModel>, classes: ClassTable) -> Rc<SysvProjection> {
        Rc::new_cyclic(|me| SysvProjection {
            model,
            live: Cell::new(0),
            me: me.clone(),
            connections: RefCell::default(),
            foreign: RefCell::default(),
            next_foreign: Cell::new(1),
            classes,
        })
    }
    /// Activate the class `name` (ProgID or braced CLSID) and return the requested interface
    /// holding one reference (`CoCreateInstance` over the class table). `iid` of `None` asks for
    /// `IDispatch`.
    pub fn create_instance(self: &Rc<Self>, name: &str, iid: Option<&Guid>) -> Result<*mut c_void, i32> {
        let entry = self.classes.resolve(name).ok_or(REGDB_E_CLASSNOTREG)?;
        self.instantiate(entry, iid.unwrap_or(&IID_IDISPATCH))
    }
    fn instantiate(self: &Rc<Self>, entry: &ClassEntry, iid: &Guid) -> Result<*mut c_void, i32> {
        let target = entry.create(self.model.as_ref()).map_err(|_| E_UNEXPECTED)?;
        let wrapper = self.wrap(target);
        let mut out = ptr::null_mut();
        let status = unsafe { query_interface(wrapper as *mut Wrapper, iid, &mut out) };
        unsafe { release(wrapper as *mut Wrapper) };
        if status == S_OK { Ok(out) } else { Err(status) }
    }
    /// The class factory (`IClassFactory*`, one reference) of the class with this CLSID.
    pub fn class_factory(self: &Rc<Self>, clsid: &Guid) -> Result<*mut c_void, i32> {
        let wanted = calc_object_model::Guid { data1: clsid.data1, data2: clsid.data2, data3: clsid.data3, data4: clsid.data4 };
        let entry = self.classes.by_clsid(&wanted).ok_or(REGDB_E_CLASSNOTREG)?.clone();
        Ok(Box::into_raw(Box::new(Factory {
            vtable: FACTORY.0.as_ptr(),
            references: Cell::new(1),
            entry,
            projection: self.clone(),
        })) as *mut c_void)
    }
    /// The Application as a raw `IDispatch*` holding one reference; the caller releases it.
    pub fn application(self: &Rc<Self>) -> *mut c_void {
        self.wrap(self.model.application())
    }
    /// Wrappers created and not yet destroyed.
    pub fn live_wrappers(&self) -> usize {
        self.live.get()
    }
    fn arg_scope(&self) -> ArgScope<'_> {
        ArgScope { projection: self, first: self.next_foreign.get() }
    }
    fn wrap(self: &Rc<Self>, target: ObjectRef) -> *mut c_void {
        self.live.set(self.live.get() + 1);
        let wrapper = Box::into_raw(Box::new(Wrapper {
            vtable: generated_sysv_vtable(target.interface).unwrap_or(&TABLE.0).as_ptr(),
            references: Cell::new(1),
            target,
            projection: self.clone(),
            container: TearOff { vtable: CONTAINER.0.as_ptr(), owner: ptr::null_mut() },
        }));
        unsafe { (*wrapper).container.owner = wrapper };
        wrapper as *mut c_void
    }
}

/// An `IClassFactory` over one class-table entry.
#[repr(C)]
struct Factory {
    vtable: *const *const c_void,
    references: Cell<u32>,
    entry: ClassEntry,
    projection: Rc<SysvProjection>,
}
const IID_ICLASSFACTORY: Guid = Guid {
    data1: 1,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};
static FACTORY: Table7 = Table7([
    factory_query_interface as *const c_void,
    factory_add_ref as *const c_void,
    factory_release as *const c_void,
    factory_create_instance as *const c_void,
    factory_lock_server as *const c_void,
]);
struct Table7([*const c_void; 5]);
unsafe impl Sync for Table7 {}
unsafe extern "C" fn factory_query_interface(this: *mut Factory, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    let iid = unsafe { *iid };
    unsafe { *out = ptr::null_mut() };
    if iid == IID_IUNKNOWN || iid == IID_ICLASSFACTORY {
        unsafe {
            *out = this as *mut c_void;
            factory_add_ref(this);
        }
        return S_OK;
    }
    E_NOINTERFACE
}
unsafe extern "C" fn factory_add_ref(this: *mut Factory) -> u32 {
    let f = unsafe { &*this };
    f.references.set(f.references.get() + 1);
    f.references.get()
}
unsafe extern "C" fn factory_release(this: *mut Factory) -> u32 {
    let f = unsafe { &*this };
    let left = f.references.get().saturating_sub(1);
    f.references.set(left);
    if left == 0 {
        drop(unsafe { Box::from_raw(this) });
    }
    left
}
unsafe extern "C" fn factory_create_instance(this: *mut Factory, outer: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if out.is_null() || iid.is_null() {
        return E_POINTER;
    }
    unsafe { *out = ptr::null_mut() };
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    guard(|| {
        let f = unsafe { &*this };
        match f.projection.instantiate(&f.entry, unsafe { &*iid }) {
            Ok(p) => {
                unsafe { *out = p };
                S_OK
            }
            Err(status) => status,
        }
    })
}
unsafe extern "C" fn factory_lock_server(_this: *mut Factory, _lock: i32) -> i32 {
    S_OK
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
            && guid.is_some_and(|g| {
                // The hidden interface with the same members in slots has 1 as its second group.
                let second = g.data2 == iid.data2 || iid.data2 == 1 && descriptor.direct_members(id).is_some();
                second && (g.data1, g.data3, g.data4) == (iid.data1, iid.data3, iid.data4)
            });
        at = descriptor.ty(id).base.as_deref().and_then(|base| descriptor.id(base));
    }
    if iid == IID_ICONNECTIONPOINTCONTAINER {
        let wrapper = unsafe { &*this };
        if wrapper.projection.source_interfaces(&wrapper.target).is_empty() {
            return E_NOINTERFACE;
        }
        unsafe {
            *out = &wrapper.container as *const TearOff as *mut c_void;
            add_ref(this);
        }
        return S_OK;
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

/// An `IDispatch*` argument: one of ours (an object of this model) or the client's own, held
/// under a handle for the call that carries it.
fn dispatch_arg(projection: &Rc<SysvProjection>, p: *const c_void) -> Result<AutoValue, AutoError> {
    if p.is_null() {
        return Ok(AutoValue::Empty);
    }
    if !is_ours(p) {
        let add: unsafe extern "C" fn(*mut c_void) -> u32 =
            unsafe { std::mem::transmute(*(*(p as *const *const *const c_void)).add(1)) };
        unsafe { add(p as *mut c_void) };
        let key = projection.next_foreign.get();
        projection.next_foreign.set(key + 1);
        projection.foreign.borrow_mut().insert(key, p as *mut c_void);
        return Ok(AutoValue::Foreign(key));
    }
    let w = unsafe { &*(p as *const Wrapper) };
    if !Rc::ptr_eq(&w.projection, projection) {
        return Err(AutoError::Status(DISP_E_TYPEMISMATCH));
    }
    Ok(AutoValue::Object(w.target.clone()))
}

fn from_variant(projection: &Rc<SysvProjection>, v: &Variant) -> Result<AutoValue, AutoError> {
    let _nested = crate::nesting::enter()?;
    let mismatch = || AutoError::Status(DISP_E_TYPEMISMATCH);
    let (vt, by_ref) = (v.vt & !VT_BYREF, v.vt & VT_BYREF != 0);
    let bits = v.value[0];
    if vt == VT_ARRAY | VT_VARIANT {
        let pointer = if by_ref {
            if bits == 0 {
                return Err(AutoError::Status(E_POINTER));
            }
            unsafe { *(bits as *const *const SafeArray) }
        } else {
            bits as *const SafeArray
        };
        return variant_array(projection, pointer);
    }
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
        VT_DISPATCH => dispatch_arg(projection, read(8)? as *const c_void)?,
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
            if bstr.is_null() {
                return Err(AutoError::Status(E_OUTOFMEMORY));
            }
            Variant::of(VT_BSTR, bstr as u64)
        }
        AutoValue::Object(target) => Variant::of(VT_DISPATCH, projection.wrap(target) as u64),
        AutoValue::Array(array) => array_variant(projection, &array)?,
        AutoValue::Foreign(key) => {
            let object = projection.foreign.borrow().get(&key).copied().ok_or(AutoError::Status(DISP_E_TYPEMISMATCH))?;
            let add: unsafe extern "C" fn(*mut c_void) -> u32 =
                unsafe { std::mem::transmute(*(*(object as *const *const *const c_void)).add(1)) };
            unsafe { add(object) };
            Variant::of(VT_DISPATCH, object as u64)
        }
    })
}

unsafe fn free_variant(v: &mut Variant, projection: &Rc<SysvProjection>) {
    let _ = projection;
    match v.vt {
        VT_BSTR | VT_DISPATCH | VT_UNKNOWN => unsafe { clear_element(v) },
        vt if vt == VT_ARRAY | VT_VARIANT => unsafe { clear_element(v) },
        _ => {}
    }
    *v = Variant::EMPTY;
}

/// Fill EXCEPINFO and choose the HRESULT for `error`, as the Windows route does.
fn fail(error: &AutoError, exception: *mut ExcepInfo) -> i32 {
    let number = error.number();
    let code = match error {
        AutoError::AfterCommit { cause, .. } => return fail(cause, exception),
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
    if member.dispid == NEW_ENUM && let Some(items) = unsafe { enumerator(this, 1) } {
        if output.is_null() {
            unsafe { items_release(items.cast()) };
        } else {
            unsafe { output.write(Variant::of(VT_UNKNOWN, items as u64)) };
        }
        return S_OK;
    }
    let _scope = projection.arg_scope();
    let mut between = None;
    let result = (|| {
        let params = unsafe { &*params };
        // `Workbooks("Book1")` in one call: a property without arguments of its own hands them
        // to the default member of the object it returns, as a type library's Invoke does.
        let mut target = &wrapper.target;
        let mut member = member;
        if params.c_args > 0 && member.invoke == InvokeKind::Get && member.arguments().next().is_none() {
            let call = Call { interface, member, args: Vec::new(), lcid };
            let AutoValue::Object(object) = projection.model.invoke(target, &call)? else {
                return Err(AutoError::Status(DISP_E_BADPARAMCOUNT));
            };
            target = between.insert(object);
            member = pick(target.interface, 0, DISPATCH_PROPERTYGET)
                .ok_or(AutoError::Status(DISP_E_BADPARAMCOUNT))?;
        }
        let interface = target.interface;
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
        let value = projection.model.invoke(target, &Call { interface, member, args, lcid })?;
        // An object result is one acquisition: release it when it cannot reach the caller.
        if output.is_null() {
            release_result(projection, &value);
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
    if let Some(object) = &between {
        projection.model.released(object);
    }
    match result {
        Ok(()) => S_OK,
        Err(e) => {
            projection.model.record_refusal(&e);
            fail(&e, exception)
        }
    }
}

// ---- `For Each` -------------------------------------------------------------------------------

/// The dispatch identifier of `_NewEnum` in every type library.
const NEW_ENUM: i32 = -4;
const S_FALSE: i32 = 1;
const VT_UNKNOWN: u16 = 13;
const IID_IENUMVARIANT: Guid =
    Guid { data1: 0x20404, data2: 0, data3: 0, data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };

/// An `IEnumVARIANT` over a collection's own `Count` and `Item`, as `enumeration.rs` is for Windows: each item is asked
/// for when the client comes to it, and a range of several areas gives the cells, rows or columns of each in turn.
#[repr(C)]
struct Items {
    vtable: *const *const c_void,
    references: Cell<u32>,
    /// Holds one reference.
    collection: *mut Wrapper,
    /// The number of the next item, from 1.
    next: Cell<i32>,
}
static ITEMS: Table = Table([
    items_query as *const c_void,
    items_add_ref as *const c_void,
    items_release as *const c_void,
    items_next as *const c_void,
    items_skip as *const c_void,
    items_reset as *const c_void,
    items_clone as *const c_void,
]);

/// The enumerator of `collection`, with one reference; `None` for an object without the members that it needs.
unsafe fn enumerator(collection: *mut Wrapper, next: i32) -> Option<*mut c_void> {
    let interface = unsafe { &*collection }.target.interface;
    getter(interface, "Item")?;
    getter(interface, "CountLarge").or_else(|| getter(interface, "Count"))?;
    unsafe { add_ref(collection) };
    let items = Items { vtable: ITEMS.0.as_ptr(), references: Cell::new(1), collection, next: Cell::new(next) };
    Some(Box::into_raw(Box::new(items)) as *mut c_void)
}
fn getter(interface: InterfaceId, name: &str) -> Option<&'static Member> {
    let d = Descriptor::get();
    [InvokeKind::Get, InvokeKind::Method].into_iter().find_map(|kind| d.member(interface, name, kind))
}

/// An object that is released with this.
struct Held<'a>(&'a SysvProjection, ObjectRef);
impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0.model.released(&self.1);
    }
}

impl SysvProjection {
    fn ask(&self, target: &ObjectRef, name: &str, index: Option<i32>) -> Result<AutoValue, AutoError> {
        let member = getter(target.interface, name).ok_or(AutoError::Status(DISP_E_MEMBERNOTFOUND))?;
        let mut args = vec![AutoValue::Missing; member.arguments().count()];
        if let (Some(index), Some(first)) = (index, args.first_mut()) {
            *first = AutoValue::I4(index);
        }
        self.model.invoke(target, &Call { interface: target.interface, member, args, lcid: 0 })
    }
    fn ask_object(&self, target: &ObjectRef, name: &str, index: Option<i32>) -> Result<Held<'_>, AutoError> {
        match self.ask(target, name, index)? {
            AutoValue::Object(object) => Ok(Held(self, object)),
            _ => Err(AutoError::Status(DISP_E_TYPEMISMATCH)),
        }
    }
    fn count(&self, target: &ObjectRef) -> Result<f64, AutoError> {
        let large = getter(target.interface, "CountLarge").is_some();
        number(&self.ask(target, if large { "CountLarge" } else { "Count" }, None)?)
    }
    /// The item with this number, from 1; `None` behind the last one.
    fn item(&self, collection: &ObjectRef, wanted: i32) -> Result<Option<AutoValue>, AutoError> {
        if getter(collection.interface, "Areas").is_some() {
            let areas = self.ask_object(collection, "Areas", None)?;
            let count = self.count(&areas.1)? as i32;
            if count > 1 {
                let mut before = 0.0;
                for area in 1..=count {
                    let mut area = self.ask_object(&areas.1, "Item", Some(area))?;
                    if let Some(view) = collection.area_view() {
                        area = self.ask_object(&area.1, view, None)?;
                    }
                    let cells = self.count(&area.1)?;
                    if f64::from(wanted) <= before + cells {
                        return self.ask(&area.1, "Item", Some((f64::from(wanted) - before) as i32)).map(Some);
                    }
                    before += cells;
                }
                return Ok(None);
            }
        }
        let there = f64::from(wanted) <= self.count(collection)?;
        let place = wanted - 1 + Descriptor::get().first_item(collection.interface);
        there.then(|| self.ask(collection, "Item", Some(place))).transpose()
    }
}

impl Items {
    /// The next item, and on to the one after it; the HRESULT when there is none.
    fn take(&self) -> Result<AutoValue, i32> {
        let collection = unsafe { &*self.collection };
        match collection.projection.item(&collection.target, self.next.get()) {
            Ok(Some(item)) => {
                self.next.set(self.next.get() + 1);
                Ok(item)
            }
            Ok(None) => Err(S_FALSE),
            Err(why) => {
                collection.projection.model.record_refusal(&why);
                Err(fail(&why, ptr::null_mut()))
            }
        }
    }
}
unsafe extern "C" fn items_query(this: *mut Items, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    let known = [IID_IUNKNOWN, IID_IENUMVARIANT].contains(unsafe { &*iid });
    unsafe { *out = if known { this as *mut c_void } else { ptr::null_mut() } };
    if !known {
        return E_NOINTERFACE;
    }
    unsafe { items_add_ref(this) };
    S_OK
}
unsafe extern "C" fn items_add_ref(this: *mut Items) -> u32 {
    let items = unsafe { &*this };
    items.references.set(items.references.get() + 1);
    items.references.get()
}
unsafe extern "C" fn items_release(this: *mut Items) -> u32 {
    let items = unsafe { &*this };
    let left = items.references.get().saturating_sub(1);
    items.references.set(left);
    if left == 0 {
        let items = unsafe { Box::from_raw(this) };
        unsafe { release(items.collection) };
    }
    left
}
unsafe extern "C" fn items_next(this: *mut Items, wanted: u32, out: *mut Variant, given: *mut u32) -> i32 {
    if !given.is_null() {
        unsafe { *given = 0 };
    }
    if out.is_null() || given.is_null() && wanted != 1 {
        return E_POINTER;
    }
    guard(|| {
        let items = unsafe { &*this };
        let projection = unsafe { &(*items.collection).projection };
        for place in 0..wanted as usize {
            let item = items.take().and_then(|item| {
                to_variant(projection, item.clone()).map_err(|why| {
                    release_result(projection, &item);
                    fail(&why, ptr::null_mut())
                })
            });
            match item {
                Ok(item) => unsafe { out.add(place).write(item) },
                Err(S_FALSE) => return S_FALSE,
                Err(why) => {
                    // Nothing is given with an error, so the client has nothing to release.
                    for earlier in 0..place {
                        unsafe { free_variant(&mut *out.add(earlier), projection) };
                    }
                    if !given.is_null() {
                        unsafe { *given = 0 };
                    }
                    return why;
                }
            }
            if !given.is_null() {
                unsafe { *given = place as u32 + 1 };
            }
        }
        S_OK
    })
}
unsafe extern "C" fn items_skip(this: *mut Items, count: u32) -> i32 {
    guard(|| {
        let items = unsafe { &*this };
        for _ in 0..count {
            match items.take() {
                Ok(item) => release_result(unsafe { &(*items.collection).projection }, &item),
                Err(why) => return why,
            }
        }
        S_OK
    })
}
unsafe extern "C" fn items_reset(this: *mut Items) -> i32 {
    unsafe { &*this }.next.set(1);
    S_OK
}
unsafe extern "C" fn items_clone(this: *mut Items, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    let items = unsafe { &*this };
    unsafe { *out = enumerator(items.collection, items.next.get()).unwrap_or_default() };
    S_OK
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
                TypeRef::Named(_) => dispatch_arg(projection, word as *const c_void)?,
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
    // `_NewEnum` has only its result.
    if member.dispid == NEW_ENUM && let Some(items) = unsafe { enumerator(this, 1) } {
        let place = member.params.iter().zip(raw).find(|(param, _)| param.has(ParamFlag::Retval));
        if let Some((_, &Raw::Word(place))) = place && place != 0 {
            unsafe { (place as *mut *mut c_void).write(items) };
            return S_OK;
        }
        unsafe { items_release(items.cast()) };
        return E_POINTER;
    }
    let _scope = projection.arg_scope();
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
                release_result(projection, &value);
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

// ---- connection points and events -----------------------------------------------------------

static CONTAINER: Table5 = Table5([
    container_query as *const c_void,
    container_add_ref as *const c_void,
    container_release as *const c_void,
    enum_connection_points as *const c_void,
    find_connection_point as *const c_void,
]);
struct Table5([*const c_void; 5]);
unsafe impl Sync for Table5 {}
static POINT: Table8 = Table8([
    point_query as *const c_void,
    point_add_ref as *const c_void,
    point_release as *const c_void,
    get_connection_interface as *const c_void,
    get_connection_point_container as *const c_void,
    advise as *const c_void,
    unadvise as *const c_void,
    enum_connections as *const c_void,
]);
struct Table8([*const c_void; 8]);
unsafe impl Sync for Table8 {}

/// One `IConnectionPoint`: a heap object with its own count, holding the owner wrapper.
#[repr(C)]
struct Point {
    vtable: *const *const c_void,
    references: Cell<u32>,
    owner: *mut Wrapper,
    interface: InterfaceId,
    sink_iid: Guid,
}

unsafe extern "C" fn container_query(this: *mut TearOff, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    unsafe { query_interface((*this).owner, iid, out) }
}
unsafe extern "C" fn container_add_ref(this: *mut TearOff) -> u32 {
    unsafe { add_ref((*this).owner) }
}
unsafe extern "C" fn container_release(this: *mut TearOff) -> u32 {
    unsafe { release((*this).owner) }
}
unsafe extern "C" fn enum_connection_points(_: *mut TearOff, out: *mut *mut c_void) -> i32 {
    if !out.is_null() {
        unsafe { *out = ptr::null_mut() };
    }
    E_NOTIMPL
}
unsafe extern "C" fn find_connection_point(this: *mut TearOff, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = ptr::null_mut() };
    let owner = unsafe { (*this).owner };
    let wrapper = unsafe { &*owner };
    let iid = unsafe { *iid };
    let d = Descriptor::get();
    let app_events = d.id("AppEvents");
    let found = wrapper.projection.source_interfaces(&wrapper.target).into_iter().find(|id| {
        let g = calc_object_model::Guid::parse(&d.ty(*id).guid);
        g.is_some_and(|g| (g.data1, g.data2, g.data3, g.data4) == (iid.data1, iid.data2, iid.data3, iid.data4))
            || (iid == IID_IDISPATCH && Some(*id) == app_events)
    });
    let Some(interface) = found else {
        return CONNECT_E_NOCONNECTION;
    };
    unsafe { add_ref(owner) };
    unsafe {
        *out = Box::into_raw(Box::new(Point {
            vtable: POINT.0.as_ptr(),
            references: Cell::new(1),
            owner,
            interface,
            sink_iid: iid,
        })) as *mut c_void;
    }
    S_OK
}

unsafe extern "C" fn point_query(this: *mut Point, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = ptr::null_mut() };
    // IConnectionPoint {B196B286-BAB4-101A-B69C-00AA00341D07}
    let point = Guid { data1: 0xB196B286, data2: 0xBAB4, data3: 0x101A, data4: [0xB6, 0x9C, 0, 0xAA, 0, 0x34, 0x1D, 7] };
    let iid = unsafe { *iid };
    if iid == IID_IUNKNOWN || iid == point {
        unsafe {
            *out = this as *mut c_void;
            point_add_ref(this);
        }
        return S_OK;
    }
    E_NOINTERFACE
}
unsafe extern "C" fn point_add_ref(this: *mut Point) -> u32 {
    let p = unsafe { &*this };
    p.references.set(p.references.get() + 1);
    p.references.get()
}
unsafe extern "C" fn point_release(this: *mut Point) -> u32 {
    let p = unsafe { &*this };
    let left = p.references.get().saturating_sub(1);
    p.references.set(left);
    if left == 0 {
        let point = unsafe { Box::from_raw(this) };
        unsafe { release(point.owner) };
    }
    left
}
unsafe extern "C" fn get_connection_interface(this: *mut Point, out: *mut Guid) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = (*this).sink_iid };
    S_OK
}
unsafe extern "C" fn get_connection_point_container(this: *mut Point, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    let owner = unsafe { (*this).owner };
    unsafe {
        *out = &(*owner).container as *const TearOff as *mut c_void;
        add_ref(owner);
    }
    S_OK
}
unsafe extern "C" fn advise(this: *mut Point, sink: *mut c_void, cookie: *mut u32) -> i32 {
    if sink.is_null() || cookie.is_null() {
        return E_POINTER;
    }
    let point = unsafe { &*this };
    let wrapper = unsafe { &*point.owner };
    // QueryInterface the sink for the connection's IID, as COM requires; the answer is held.
    let query: unsafe extern "C" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
        unsafe { std::mem::transmute(*(*(sink as *const *const *const c_void))) };
    let mut held = ptr::null_mut();
    if unsafe { query(sink, &point.sink_iid, &mut held) } != S_OK || held.is_null() {
        return CONNECT_E_CANNOTCONNECT;
    }
    let mut all = wrapper.projection.connections.borrow_mut();
    let subs = all.entry((wrapper.target.clone(), point.interface)).or_default();
    let Some(next) = subs.next.checked_add(1) else {
        drop(all);
        unsafe { release_foreign(held) };
        return CONNECT_E_ADVISELIMIT;
    };
    subs.next = next;
    subs.sinks.insert(next, held);
    unsafe { *cookie = next };
    S_OK
}
unsafe extern "C" fn unadvise(this: *mut Point, cookie: u32) -> i32 {
    let point = unsafe { &*this };
    let wrapper = unsafe { &*point.owner };
    // A sink's Release may reenter: remove it before releasing.
    let removed = wrapper
        .projection
        .connections
        .borrow_mut()
        .get_mut(&(wrapper.target.clone(), point.interface))
        .and_then(|subs| subs.sinks.remove(&cookie));
    match removed {
        Some(sink) => {
            unsafe { release_foreign(sink) };
            S_OK
        }
        None => CONNECT_E_NOCONNECTION,
    }
}
unsafe extern "C" fn enum_connections(_: *mut Point, out: *mut *mut c_void) -> i32 {
    if !out.is_null() {
        unsafe { *out = ptr::null_mut() };
    }
    E_NOTIMPL
}
unsafe fn release_foreign(object: *mut c_void) {
    let f: unsafe extern "C" fn(*mut c_void) -> u32 =
        unsafe { std::mem::transmute(*(*(object as *const *const *const c_void)).add(2)) };
    unsafe { f(object) };
}

impl Drop for SysvProjection {
    fn drop(&mut self) {
        let all = std::mem::take(&mut *self.connections.borrow_mut());
        for subs in all.into_values() {
            for sink in subs.sinks.into_values() {
                unsafe { release_foreign(sink) };
            }
        }
    }
}

impl SysvProjection {
    fn source_interfaces(&self, target: &ObjectRef) -> Vec<InterfaceId> {
        let d = Descriptor::get();
        d.types()
            .filter(|(id, ty)| {
                // The objects of the VBA editor's events go by their class: their interface has no members.
                *id == target.interface
                    || ty.coclass_interfaces.iter().any(|i| i.default && !i.source && d.id(&i.name) == Some(target.interface))
            })
            .flat_map(|(_, ty)| {
                ty.coclass_interfaces.iter().filter(|i| i.source).filter_map(|i| d.id(&i.name))
            })
            .collect()
    }
    fn events_enabled(self: &Rc<Self>) -> Result<bool, AutoError> {
        let d = Descriptor::get();
        let interface = d.default_interface(d.id("Application").expect("Application"));
        let member = d.member(interface, "EnableEvents", InvokeKind::Get).expect("EnableEvents");
        let value = self.model.invoke(
            &self.model.application(),
            &Call { interface, member, args: vec![], lcid: 0 },
        )?;
        match value {
            AutoValue::Bool(enabled) => Ok(enabled),
            _ => Err(AutoError::Status(DISP_E_TYPEMISMATCH)),
        }
    }
    fn raise_event(
        self: &Rc<Self>,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        args: &[AutoValue],
        cancel: Option<&mut bool>,
    ) -> Result<(), AutoError> {
        // One wrapper per object argument, released after delivery (even with no subscribers).
        let mut arguments = Vec::new();
        let mut converted = Ok(());
        for arg in args {
            match to_variant(self, arg.clone()) {
                Ok(v) => arguments.push(v),
                Err(e) => {
                    converted = Err(e);
                    break;
                }
            }
        }
        let outcome = converted.and_then(|()| self.deliver(source, interface, event, &mut arguments, cancel));
        for v in arguments.iter_mut() {
            unsafe { free_variant(v, self) };
        }
        // Object arguments that never became wrappers still return their acquisition.
        if let Some(position) = args.len().checked_sub(arguments.len()).filter(|n| *n > 0) {
            for arg in &args[args.len() - position..] {
                if let AutoValue::Object(o) = arg {
                    self.model.released(o);
                }
            }
        }
        outcome
    }
    fn deliver(
        self: &Rc<Self>,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        arguments: &mut Vec<Variant>,
        cancel: Option<&mut bool>,
    ) -> Result<(), AutoError> {
        if !self.events_enabled()? {
            return Ok(());
        }
        let d = Descriptor::get();
        let interface = d.id(interface).ok_or(AutoError::Status(CONNECT_E_NOCONNECTION))?;
        if !self.source_interfaces(source).contains(&interface) {
            return Err(AutoError::Status(CONNECT_E_NOCONNECTION));
        }
        let member = d
            .member(interface, event, InvokeKind::Method)
            .ok_or(AutoError::Status(DISP_E_MEMBERNOTFOUND))?;
        let count = arguments.len() + usize::from(cancel.is_some());
        if count != member.arguments().count() {
            return Err(AutoError::Status(DISP_E_BADPARAMCOUNT));
        }
        let mut cancel_value: i16 = cancel.as_ref().map_or(0, |c| if **c { -1 } else { 0 });
        if cancel.is_some() {
            use calc_object_model::ParamFlag::{In, Out};
            if !member.arguments().last().is_some_and(|p| p.ty == "BOOL*" && p.has(In) && p.has(Out)) {
                return Err(AutoError::Status(DISP_E_TYPEMISMATCH));
            }
            // The pointee lives through every synchronous Invoke and is shared by all sinks.
            arguments.push(Variant::of(VT_BYREF | VT_BOOL, &mut cancel_value as *mut i16 as u64));
        }
        let sinks: Vec<*mut c_void> = {
            let all = self.connections.borrow();
            all.get(&(source.clone(), interface)).map(|s| s.sinks.values().copied().collect()).unwrap_or_default()
        };
        // Hold each sink across its call: an Unadvise inside a handler must not free it under us.
        for sink in &sinks {
            let add: unsafe extern "C" fn(*mut c_void) -> u32 =
                unsafe { std::mem::transmute(*(*(*sink as *const *const *const c_void)).add(1)) };
            unsafe { add(*sink) };
        }
        // X0 measured Excel AppEvents: declaration order with named argument DISPIDs 0,1,...
        let mut named: Vec<i32> = (0..count as i32).collect();
        let params = DispParams {
            rgvarg: arguments.as_mut_ptr(),
            rgdispid_named_args: named.as_mut_ptr(),
            c_args: count as u32,
            c_named_args: named.len() as u32,
        };
        let mut first = None;
        for sink in sinks {
            let invoke: unsafe extern "C" fn(
                *mut c_void,
                i32,
                *const Guid,
                u32,
                u16,
                *const DispParams,
                *mut Variant,
                *mut ExcepInfo,
                *mut u32,
            ) -> i32 = unsafe { std::mem::transmute(*(*(sink as *const *const *const c_void)).add(6)) };
            let mut exception: ExcepInfo = unsafe { std::mem::zeroed() };
            let hr = unsafe {
                invoke(
                    sink,
                    member.dispid,
                    &IID_NULL,
                    0,
                    DISPATCH_METHOD | DISPATCH_PROPERTYGET,
                    &params,
                    ptr::null_mut(),
                    &mut exception,
                    ptr::null_mut(),
                )
            };
            unsafe {
                sys_free_string(exception.source);
                sys_free_string(exception.description);
                sys_free_string(exception.help_file);
                release_foreign(sink);
            }
            // A program that handles some of the events alone says so of the others.
            if hr < 0 && hr != DISP_E_MEMBERNOTFOUND {
                first.get_or_insert(AutoError::Status(hr));
            }
        }
        if let Some(cancel) = cancel {
            *cancel = cancel_value != 0;
        }
        first.map_or(Ok(()), Err)
    }
}

impl calc_object_model::EventSource for SysvProjection {
    fn raise(&self, source: &ObjectRef, interface: &str, event: &str, args: &[AutoValue]) -> Result<(), AutoError> {
        let me = self.me.upgrade().ok_or(AutoError::Disconnected)?;
        me.raise_event(source, interface, event, args, None)
    }
    fn raise_with_cancel(
        &self,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        args: &[AutoValue],
        cancel: &mut bool,
    ) -> Result<(), AutoError> {
        let me = self.me.upgrade().ok_or(AutoError::Disconnected)?;
        me.raise_event(source, interface, event, args, Some(cancel))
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
    use calc_host::automation::WorkbookAutomation;
    use std::cell::RefCell;
    use std::process::Command;

    struct Host;
    impl ApplicationHost for Host {
        fn hwnd(&self) -> isize {
            7
        }
        fn run(&self, name: &str, args: &[AutoValue]) -> Result<AutoValue, AutoError> {
            if name == "Echo" {
                return Ok(args[0].clone());
            }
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
        static HANDLE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        // One build and load per test process: parallel tests must not rewrite the object.
        *HANDLE.get_or_init(build_client) as *mut c_void
    }
    fn build_client() -> usize {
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
        handle as usize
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

    /// Native-only: a class factory found by CLSID creates the Application as IDispatch, refuses
    /// aggregation, and an unknown class or ProgID is REGDB_E_CLASSNOTREG.
    #[test]
    fn class_table_activates_through_factory_and_create_instance() {
        let projection = projection();
        let clsid = guid_of("Application");
        let factory = projection.class_factory(&clsid).unwrap() as *mut Factory;
        let mut out = ptr::null_mut();
        unsafe {
            assert_eq!(factory_create_instance(factory, 1usize as *mut c_void, &IID_IDISPATCH, &mut out), CLASS_E_NOAGGREGATION);
            assert!(out.is_null());
            assert_eq!(factory_create_instance(factory, ptr::null_mut(), &IID_IDISPATCH, &mut out), S_OK);
            assert!(is_ours(out));
            let made = out;
            assert_eq!(factory_create_instance(factory, ptr::null_mut(), &Guid { data1: 9, ..IID_NULL }, &mut out), E_NOINTERFACE);
            assert!(out.is_null());
            release(made as *mut Wrapper);
            assert_eq!(factory_release(factory), 0);
        }
        assert_eq!(projection.live_wrappers(), 0);
        let by_name = projection.create_instance("Excel.Application", None).unwrap();
        unsafe { release(by_name as *mut Wrapper) };
        let early = projection.create_instance("{00024500-0000-0000-C000-000000000046}", Some(&guid_of("_Application"))).unwrap();
        unsafe { release(early as *mut Wrapper) };
        assert_eq!(projection.create_instance("No.Such", None), Err(REGDB_E_CLASSNOTREG));
        assert_eq!(projection.class_factory(&IID_NULL).err(), Some(REGDB_E_CLASSNOTREG));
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

    /// The C sink's functions, resolved from the loaded client library.
    struct Sinks {
        new: unsafe extern "C" fn(i32) -> *mut c_void,
        refs: unsafe extern "C" fn(*mut c_void) -> i32,
        calls: unsafe extern "C" fn(*mut c_void) -> i32,
        dispid: unsafe extern "C" fn(*mut c_void) -> i32,
        cargs: unsafe extern "C" fn(*mut c_void) -> u32,
        cnamed: unsafe extern "C" fn(*mut c_void) -> u32,
        vt0: unsafe extern "C" fn(*mut c_void) -> u32,
        named0: unsafe extern "C" fn(*mut c_void) -> i32,
        find: unsafe extern "C" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        advise: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut u32) -> i32,
        unadvise: unsafe extern "C" fn(*mut c_void, u32) -> i32,
        release: unsafe extern "C" fn(*mut c_void) -> u32,
        query: unsafe extern "C" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        free: unsafe extern "C" fn(*mut c_void),
    }
    fn sinks() -> Sinks {
        let h = client();
        unsafe {
            Sinks {
                new: std::mem::transmute(symbol(h, "sink_new")),
                refs: std::mem::transmute(symbol(h, "sink_refs")),
                calls: std::mem::transmute(symbol(h, "sink_calls")),
                dispid: std::mem::transmute(symbol(h, "sink_last_dispid")),
                cargs: std::mem::transmute(symbol(h, "sink_cargs")),
                cnamed: std::mem::transmute(symbol(h, "sink_cnamed")),
                vt0: std::mem::transmute(symbol(h, "sink_vt0")),
                named0: std::mem::transmute(symbol(h, "sink_named0")),
                find: std::mem::transmute(symbol(h, "client_find_point")),
                advise: std::mem::transmute(symbol(h, "client_advise")),
                unadvise: std::mem::transmute(symbol(h, "client_unadvise")),
                release: std::mem::transmute(symbol(h, "client_release")),
                query: std::mem::transmute(symbol(h, "client_query")),
                free: std::mem::transmute(symbol(h, "sink_free")),
            }
        }
    }

    /// Native-only: AppEvents.SheetChange reaches a C IDispatch sink; Unadvise and release leave
    /// no wrapper, and a disabled EnableEvents delivers nothing.
    #[test]
    fn app_events_reach_a_c_sink_and_leak_nothing() {
        use calc_object_model::{EventSource, ObjectKey, profile::values_only::object};
        let c = sinks();
        let projection = projection();
        let app = projection.application();
        let mut container = ptr::null_mut();
        assert_eq!(unsafe { (c.query)(app, &IID_ICONNECTIONPOINTCONTAINER, &mut container) }, 0);
        let mut point = ptr::null_mut();
        assert_eq!(unsafe { (c.find)(container, &IID_IDISPATCH, &mut point) }, 0);
        let sink = unsafe { (c.new)(0) };
        let mut cookie = 0;
        assert_eq!(unsafe { (c.advise)(point, sink, &mut cookie) }, 0);
        assert_eq!(unsafe { (c.refs)(sink) }, 2, "Advise holds the sink");
        let args = [
            AutoValue::Object(object("Worksheet", ObjectKey::Host(1))),
            AutoValue::Object(object("Range", ObjectKey::Host(2))),
        ];
        let source = projection.model.application();
        projection.raise(&source, "AppEvents", "SheetChange", &args).unwrap();
        unsafe {
            assert_eq!((c.calls)(sink), 1);
            assert_eq!((c.cargs)(sink), 2);
            assert_eq!((c.cnamed)(sink), 2);
            assert_eq!((c.vt0)(sink), u32::from(VT_DISPATCH));
            assert_eq!((c.named0)(sink), 0);
            assert_eq!(
                (c.dispid)(sink),
                Descriptor::get().dispid_of(Descriptor::get().id("AppEvents").unwrap(), "SheetChange").unwrap()
            );
        }
        assert_eq!(projection.live_wrappers(), 1, "delivery wrappers were released");
        assert_eq!(unsafe { (c.unadvise)(point, cookie) }, 0);
        assert_eq!(unsafe { (c.refs)(sink) }, 1);
        assert_eq!(unsafe { (c.unadvise)(point, cookie) }, CONNECT_E_NOCONNECTION);
        unsafe {
            (c.release)(point);
            (c.release)(container);
            release(app as *mut Wrapper);
            (c.free)(sink);
        }
        assert_eq!(projection.live_wrappers(), 0);
    }

    /// Native-only: WorkbookEvents.BeforeSave gives a C sink the synchronous ByRef Cancel.
    #[test]
    fn c_sink_can_cancel_a_workbook_event_through_the_byref_boolean() {
        use calc_object_model::{EventSource, ObjectKey, profile::values_only::object};
        let c = sinks();
        let projection = projection();
        let workbook = object("Workbook", ObjectKey::Workbook(1));
        let wrapper = projection.wrap(workbook.clone());
        let mut container = ptr::null_mut();
        assert_eq!(unsafe { (c.query)(wrapper, &IID_ICONNECTIONPOINTCONTAINER, &mut container) }, 0);
        let d = Descriptor::get();
        let iid = calc_object_model::Guid::parse(&d.ty(d.id("WorkbookEvents").unwrap()).guid).unwrap();
        let iid = Guid { data1: iid.data1, data2: iid.data2, data3: iid.data3, data4: iid.data4 };
        let mut point = ptr::null_mut();
        assert_eq!(unsafe { (c.find)(container, &iid, &mut point) }, 0);
        let (without, mut other) = (unsafe { (c.new)(2) }, 0);
        assert_eq!(unsafe { (c.advise)(point, without, &mut other) }, 0);
        let mut cancel = false;
        // One that has no handler for this event is no reason to fail what raises it.
        projection
            .raise_with_cancel(&workbook, "WorkbookEvents", "BeforeSave", &[AutoValue::Bool(false)], &mut cancel)
            .unwrap();
        assert_eq!((cancel, unsafe { (c.calls)(without) }), (false, 1));
        let sink = unsafe { (c.new)(1) };
        let mut cookie = 0;
        assert_eq!(unsafe { (c.advise)(point, sink, &mut cookie) }, 0);
        projection
            .raise_with_cancel(&workbook, "WorkbookEvents", "BeforeSave", &[AutoValue::Bool(false)], &mut cancel)
            .unwrap();
        assert!(cancel, "the sink set Cancel");
        assert_eq!(unsafe { (c.calls)(sink) }, 1);
        unsafe {
            (c.unadvise)(point, other);
            (c.free)(without);
            (c.unadvise)(point, cookie);
            (c.release)(point);
            (c.release)(container);
            release(wrapper as *mut Wrapper);
            (c.free)(sink);
        }
        assert_eq!(projection.live_wrappers(), 0);
    }

    struct SessionHost {
        session: RefCell<calc_host::HostSession>,
    }
    impl ApplicationHost for SessionHost {
        fn hwnd(&self) -> isize {
            1
        }
        fn run(&self, _: &str, _: &[AutoValue]) -> Result<AutoValue, AutoError> {
            Err(AutoError::Disconnected)
        }
        fn events_enabled(&self) -> bool {
            true
        }
        fn set_events_enabled(&self, _: bool) {}
    }
    impl calc_host::automation::AutomationHost for SessionHost {
        fn with_invocation(
            &self,
            _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Result<AutoValue, AutoError>,
        ) -> Option<Result<AutoValue, AutoError>> {
            None
        }
        fn with_session(
            &self,
            f: &mut dyn FnMut(&calc_host::HostSession) -> Result<AutoValue, AutoError>,
        ) -> Result<AutoValue, AutoError> {
            let session = self.session.try_borrow().map_err(|_| calc_host::automation::busy())?;
            f(&session)
        }
        fn with_session_mut(
            &self,
            f: &mut dyn FnMut(&mut calc_host::HostSession) -> Result<AutoValue, AutoError>,
        ) -> Result<AutoValue, AutoError> {
            let mut session = self.session.try_borrow_mut().map_err(|_| calc_host::automation::busy())?;
            f(&mut session)
        }
    }

    fn real_session() -> (Rc<SessionHost>, Rc<WorkbookAutomation>, Rc<SysvProjection>) {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
        let session = HostSession::open(
            std::sync::Arc::new(MemorySource::new(
                include_bytes!("../../calc-host/tests/fixtures/dc_09v/formats.xlsx").to_vec(),
            )),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let host = Rc::new(SessionHost { session: RefCell::new(session) });
        let model = Rc::new(WorkbookAutomation::new(host.clone()));
        model.context_changed(&host.session.borrow());
        let projection = SysvProjection::new(model.clone());
        (host, model, projection)
    }

    /// Native-only: a two-dimensional SAFEARRAY crosses the C boundary both ways: Range.Value2 put
    /// with a 2x3 array, then get, keeping the row/column order and the 1-based bounds.
    #[test]
    fn c_client_round_trips_a_matrix_through_range_value2() {
        let handle = client();
        let invoke: unsafe extern "C" fn(
            *mut c_void,
            *const std::ffi::c_char,
            i32,
            *mut Variant,
            u32,
            *mut Variant,
            *const Helpers,
            *mut i32,
        ) -> i32 = unsafe { std::mem::transmute(symbol(handle, "client_invoke")) };
        let (_host, _model, projection) = real_session();
        let app = projection.application();
        let call = |object: *mut c_void, name: &str, put: bool, args: &mut [Variant]| {
            let name = std::ffi::CString::new(name).unwrap();
            let mut out = Variant::EMPTY;
            let mut scode = 0;
            let hr = unsafe {
                invoke(object, name.as_ptr(), put as i32, args.as_mut_ptr(), args.len() as u32, &mut out, &HELPERS, &mut scode)
            };
            (hr, out, scode)
        };
        let units: Vec<u16> = "B2:D3".encode_utf16().collect();
        let mut arg = [Variant::of(VT_BSTR, unsafe { sys_alloc_string_len(units.as_ptr(), units.len() as u32) } as u64)];
        let (hr, range, _) = call(app, "Range", false, &mut arg);
        unsafe { sys_free_string(arg[0].value[0] as *mut u16) };
        assert_eq!(hr, 0);
        let range = range.value[0] as *mut c_void;

        let values: Vec<AutoValue> = (1..=6).map(|n| AutoValue::R8(f64::from(n))).collect();
        let matrix = calc_object_model::AutoArray::matrix(2, 3, (1, 1), values);
        let mut put = [array_variant(&projection, &matrix).unwrap()];
        // SAFEARRAY(VARIANT) rank 2: stored bounds are [columns, rows]; elements column-major.
        let header = unsafe { &*(put[0].value[0] as *const SafeArray) };
        assert_eq!((header.dims, header.element_size), (2, 24));
        assert_eq!(header.bounds().iter().map(|b| b.elements).collect::<Vec<_>>(), [3, 2]);
        let second_row_first_column = unsafe { &*header.data.add(1) };
        assert_eq!(f64::from_bits(second_row_first_column.value[0]), 4.0);
        let (hr, _, scode) = call(range, "Value2", true, &mut put);
        assert_eq!((hr, scode), (0, 0));
        unsafe { clear_variant(&projection, &mut put[0]) };

        let (hr, got, _) = call(range, "Value2", false, &mut []);
        assert_eq!(hr, 0);
        assert_eq!(got.vt, VT_ARRAY | VT_VARIANT);
        let AutoValue::Array(array) = variant_array(&projection, got.value[0] as *const SafeArray).unwrap() else {
            panic!("array")
        };
        assert_eq!(array.grid_size(), (2, 3));
        let numbers: Vec<f64> = array.values.iter().map(|v| number(v).unwrap()).collect();
        assert_eq!(numbers, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        unsafe {
            sys_safe_array_destroy(got.value[0] as *mut SafeArray);
            release(range as *mut Wrapper);
            release(app as *mut Wrapper);
        }
        assert_eq!(projection.live_wrappers(), 0);
    }

    /// Native-only: a C client goes over a collection, and over every area of a range, by `_NewEnum` and IEnumVARIANT.
    #[test]
    fn c_client_goes_over_collections_and_over_every_area() {
        let handle = client();
        type Invoke = unsafe extern "C" fn(*mut c_void, *const std::ffi::c_char, i32, *mut Variant, u32, *mut Variant, *const Helpers, *mut i32) -> i32;
        type Each = unsafe extern "C" fn(*mut c_void, u32, *mut Variant, *mut u32) -> i32;
        let invoke: Invoke = unsafe { std::mem::transmute(symbol(handle, "client_invoke")) };
        let each: Each = unsafe { std::mem::transmute(symbol(handle, "client_each")) };
        let (_host, _model, projection) = real_session();
        let get = |object: *mut c_void, name: &str, args: &mut [Variant]| {
            let name = std::ffi::CString::new(name).unwrap();
            let (mut out, mut scode) = (Variant::EMPTY, 0);
            let hr = unsafe { invoke(object, name.as_ptr(), 0, args.as_mut_ptr(), args.len() as u32, &mut out, &HELPERS, &mut scode) };
            assert_eq!(hr, 0, "{name:?} {scode:x}");
            out
        };
        let app = projection.application();
        let units: Vec<u16> = "A1:B2,D1:E2".encode_utf16().collect();
        let mut arg = [Variant::of(VT_BSTR, unsafe { sys_alloc_string_len(units.as_ptr(), units.len() as u32) } as u64)];
        let mut range = get(app, "Range", &mut arg);
        unsafe { clear_variant(&projection, &mut arg[0]) };
        let mut books = get(app, "Workbooks", &mut []);
        for (collection, count) in [(&range, 8), (&books, 1)] {
            let mut items = get(collection.value[0] as *mut c_void, "_NewEnum", &mut []);
            assert_eq!(items.vt, VT_UNKNOWN);
            let (mut found, mut given) = ([Variant::EMPTY; 9], 0);
            assert_eq!(unsafe { each(items.value[0] as *mut c_void, 3, found.as_mut_ptr(), &mut given) }, 0);
            assert_eq!(given, count);
            for (index, item) in found[..count as usize].iter_mut().enumerate() {
                assert_eq!(item.vt, VT_DISPATCH);
                if count == 8 {
                    let object = item.value[0] as *mut c_void;
                    let at = (get(object, "Row", &mut []).value[0], get(object, "Column", &mut []).value[0]);
                    assert_eq!(at, ([1, 1, 2, 2, 1, 1, 2, 2][index], [1, 2, 1, 2, 4, 5, 4, 5][index]));
                }
                unsafe { clear_variant(&projection, item) };
            }
            unsafe { clear_variant(&projection, &mut items) };
        }
        unsafe {
            clear_variant(&projection, &mut range);
            clear_variant(&projection, &mut books);
            release(app as *mut Wrapper);
        }
        assert_eq!(projection.live_wrappers(), 0, "no wrapper leaked");
    }

    /// Native-only: the typed interface of a document property, whose `Parent` returns its object and no HRESULT.
    #[test]
    fn a_document_property_has_its_typed_interface() {
        let (_host, model, projection) = real_session();
        let d = Descriptor::get();
        let app = model.application();
        let get = |target: &ObjectRef, name: &str, args: Vec<AutoValue>| {
            let member = d.member(target.interface, name, InvokeKind::Get).unwrap();
            match model.invoke(target, &Call { interface: target.interface, member, args, lcid: 0 }).unwrap() {
                AutoValue::Object(object) => object,
                other => panic!("{name}: {other:?}"),
            }
        };
        let book = get(&app, "ActiveWorkbook", vec![]);
        let all = get(&book, "BuiltinDocumentProperties", vec![]);
        let author = projection.wrap(get(&all, "Item", vec![AutoValue::text("Author")]));
        let mut typed = ptr::null_mut();
        assert_eq!(unsafe { query_interface(author as *mut Wrapper, &guid_of("DocumentProperty"), &mut typed) }, S_OK);
        let slot = |member: &str| slot_of("DocumentProperty", member, InvokeKind::Get) as usize;
        let table = unsafe { *(typed as *const *const *const c_void) };
        let name: unsafe extern "C" fn(*mut c_void, i32, *mut *mut u16) -> i32 = unsafe { std::mem::transmute(*table.add(slot("Name"))) };
        let mut text = ptr::null_mut();
        assert_eq!(unsafe { name(typed, 0, &mut text) }, S_OK);
        assert_eq!(bstr_text(text).to_string_lossy(), "Author");
        unsafe { sys_free_string(text) };
        let parent: unsafe extern "C" fn(*mut c_void) -> *mut c_void = unsafe { std::mem::transmute(*table.add(slot("Parent"))) };
        let parent = unsafe { parent(typed) };
        assert!(is_ours(parent));
        unsafe {
            release(parent as *mut Wrapper);
            release(typed as *mut Wrapper);
            release(author as *mut Wrapper);
        }
        assert_eq!(projection.live_wrappers(), 0);
    }

    /// Native-only: a C client drives a real WorkbookAutomation over a HostSession: Range.Value2
    /// get and put through IDispatch, and the resulting AppEvents.SheetChange on a C sink.
    #[test]
    fn c_client_reads_and_writes_range_value2_on_a_real_session() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, automation::WorkbookAutomation};
        let c = sinks();
        let handle = client();
        let invoke: unsafe extern "C" fn(
            *mut c_void,
            *const std::ffi::c_char,
            i32,
            *mut Variant,
            u32,
            *mut Variant,
            *const Helpers,
            *mut i32,
        ) -> i32 = unsafe { std::mem::transmute(symbol(handle, "client_invoke")) };
        let session = HostSession::open(
            std::sync::Arc::new(MemorySource::new(
                include_bytes!("../../calc-host/tests/fixtures/dc_09v/formats.xlsx").to_vec(),
            )),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let host = Rc::new(SessionHost { session: RefCell::new(session) });
        let model = Rc::new(WorkbookAutomation::new(host.clone()));
        model.context_changed(&host.session.borrow());
        let projection = SysvProjection::new(model.clone());
        host.session
            .borrow_mut()
            .set_workbook_event_observer(Some(model.observer(projection.clone())));
        let call = |object: *mut c_void, name: &str, put: bool, args: &mut [Variant]| {
            let name = std::ffi::CString::new(name).unwrap();
            let mut out = Variant::EMPTY;
            let mut scode = 0;
            let hr = unsafe {
                invoke(object, name.as_ptr(), put as i32, args.as_mut_ptr(), args.len() as u32, &mut out, &HELPERS, &mut scode)
            };
            (hr, out, scode)
        };
        let text = |s: &str| {
            let units: Vec<u16> = s.encode_utf16().collect();
            Variant::of(VT_BSTR, unsafe { sys_alloc_string_len(units.as_ptr(), units.len() as u32) } as u64)
        };

        let app = projection.application();
        // Early-bound _Application::get_Range(Cell1, Cell2) through the generated vtable.
        let early_range: unsafe extern "C" fn(*mut c_void, i32, *const Helpers, *const u16, u32, *mut *mut c_void) -> i32 =
            unsafe { std::mem::transmute(symbol(handle, "client_early_range")) };
        let a1: Vec<u16> = "A1".encode_utf16().collect();
        let mut early = ptr::null_mut();
        let slot = slot_of("_Application", "Range", InvokeKind::Get);
        assert_eq!(unsafe { early_range(app, slot, &HELPERS, a1.as_ptr(), 2, &mut early) }, 0);
        assert!(is_ours(early));
        unsafe { release(early as *mut Wrapper) };
        let mut arg = [text("A1")];
        let (hr, range, scode) = call(app, "Range", false, &mut arg);
        unsafe { sys_free_string(arg[0].value[0] as *mut u16) };
        assert_eq!((hr, scode), (0, 0), "Application.Range(\"A1\")");
        assert_eq!(range.vt, VT_DISPATCH);
        let range = range.value[0] as *mut c_void;

        // Subscribe a C sink to AppEvents before the write.
        let mut container = ptr::null_mut();
        assert_eq!(unsafe { (c.query)(app, &IID_ICONNECTIONPOINTCONTAINER, &mut container) }, 0);
        let mut point = ptr::null_mut();
        assert_eq!(unsafe { (c.find)(container, &IID_IDISPATCH, &mut point) }, 0);
        let sink = unsafe { (c.new)(0) };
        let mut cookie = 0;
        assert_eq!(unsafe { (c.advise)(point, sink, &mut cookie) }, 0);

        let (hr, before, _) = call(range, "Value2", false, &mut []);
        assert_eq!(hr, 0);
        let mut value = [Variant::of(VT_R8, 42.5f64.to_bits())];
        let (hr, _, scode) = call(range, "Value2", true, &mut value);
        assert_eq!((hr, scode), (0, 0), "Range.Value2 = 42.5");
        let (hr, after, _) = call(range, "Value2", false, &mut []);
        assert_eq!((hr, after.vt, f64::from_bits(after.value[0])), (0, VT_R8, 42.5), "was {:?}", before.vt);
        // The write and each dependent recalculated cell raise SheetChange (the fixture has formulas).
        assert!(unsafe { (c.calls)(sink) } >= 1, "SheetChange for the write");
        let d = Descriptor::get();
        assert_eq!(
            unsafe { (c.dispid)(sink) },
            d.dispid_of(d.id("AppEvents").unwrap(), "SheetChange").unwrap()
        );

        unsafe {
            assert_eq!((c.unadvise)(point, cookie), 0);
            (c.release)(point);
            (c.release)(container);
            release(range as *mut Wrapper);
            release(app as *mut Wrapper);
            (c.free)(sink);
        }
        assert_eq!(projection.live_wrappers(), 0, "no wrapper leaked");
    }

    /// Native-only: a client's own IDispatch passed to Application.Run is held for the call, may
    /// come back as the result, and is released exactly as often as it was held.
    #[test]
    fn a_clients_own_dispatch_argument_is_held_for_the_call_and_released() {
        let c = sinks();
        let handle = client();
        let invoke: unsafe extern "C" fn(
            *mut c_void,
            *const std::ffi::c_char,
            i32,
            *mut Variant,
            u32,
            *mut Variant,
            *const Helpers,
            *mut i32,
        ) -> i32 = unsafe { std::mem::transmute(symbol(handle, "client_invoke")) };
        let projection = projection();
        let app = projection.application();
        let sink = unsafe { (c.new)(0) };
        let name: Vec<u16> = "Echo".encode_utf16().collect();
        // IDispatch order: the last argument first.
        let mut args = [
            Variant::of(VT_DISPATCH, sink as u64),
            Variant::of(VT_BSTR, unsafe { sys_alloc_string_len(name.as_ptr(), 4) } as u64),
        ];
        let mut out = Variant::EMPTY;
        let mut scode = 0;
        let run = std::ffi::CString::new("Run").unwrap();
        let hr = unsafe { invoke(app, run.as_ptr(), 0, args.as_mut_ptr(), 2, &mut out, &HELPERS, &mut scode) };
        unsafe { sys_free_string(args[1].value[0] as *mut u16) };
        assert_eq!((hr, scode), (0, 0));
        assert_eq!((out.vt, out.value[0]), (VT_DISPATCH, sink as u64), "the same object comes back");
        assert_eq!(unsafe { (c.refs)(sink) }, 2, "the argument hold was released, the result holds one");
        unsafe { clear_variant(&projection, &mut out) };
        assert_eq!(unsafe { (c.refs)(sink) }, 1);
        unsafe {
            release(app as *mut Wrapper);
            (c.free)(sink);
        }
        assert_eq!(projection.live_wrappers(), 0);
    }
}

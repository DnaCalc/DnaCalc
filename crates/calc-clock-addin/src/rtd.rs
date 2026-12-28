//! The clock as the COM object that Excel's `RTD` function asks for.
//!
//! Everything runs on the one thread that made the object. Its timer comes with that thread's window messages, so
//! Excel hears of a tick between two of its own steps and never in the middle of a calculation.
#![allow(non_snake_case)]
use crate::register::CLASS;
use calc_clock::{Server, Update};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    rc::{Rc, Weak},
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::{
            CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, DISP_E_BADPARAMCOUNT, DISP_E_MEMBERNOTFOUND, DISP_E_UNKNOWNNAME,
            E_INVALIDARG, E_NOTIMPL, E_POINTER, HWND, S_FALSE, S_OK, VARIANT_BOOL, VARIANT_TRUE,
        },
        System::{
            Com::{
                DISPATCH_FLAGS, DISPPARAMS, EXCEPINFO, IClassFactory, IClassFactory_Impl, IDispatch, IDispatch_Impl, IDispatch_Vtbl,
                ITypeInfo, SAFEARRAY, SAFEARRAYBOUND,
            },
            Ole::{SafeArrayCreate, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayPutElement},
            Variant::{VARIANT, VARIANT_0_0, VT_ARRAY, VT_BYREF, VT_ERROR, VT_VARIANT, VariantChangeType, VAR_CHANGE_FLAGS, VT_BSTR, VT_I4},
        },
        UI::WindowsAndMessaging::{KillTimer, SetTimer},
    },
    core::{BOOL, GUID, HRESULT, IUnknown, Interface, PCWSTR, Ref, Result, implement, interface},
};

#[interface("EC0E6191-DB51-11D3-8F3E-00C04F3651B8")]
unsafe trait IRtdServer: IDispatch {
    fn ServerStart(&self, callback: *mut c_void, result: *mut i32) -> HRESULT;
    fn ConnectData(&self, topic: i32, strings: *mut *mut SAFEARRAY, fresh: *mut VARIANT_BOOL, result: *mut VARIANT) -> HRESULT;
    fn RefreshData(&self, count: *mut i32, result: *mut *mut SAFEARRAY) -> HRESULT;
    fn DisconnectData(&self, topic: i32) -> HRESULT;
    fn Heartbeat(&self, result: *mut i32) -> HRESULT;
    fn ServerTerminate(&self) -> HRESULT;
}

#[interface("A43788C1-D91B-11D3-8F39-00C04F3651B8")]
unsafe trait IRTDUpdateEvent: IDispatch {
    fn UpdateNotify(&self) -> HRESULT;
    fn HeartbeatInterval(&self, result: *mut i32) -> HRESULT;
    fn SetHeartbeatInterval(&self, value: i32) -> HRESULT;
    fn Disconnect(&self) -> HRESULT;
}

/// How often the clock looks at the time, in milliseconds.
const LOOK: u32 = 15;
/// Excel's `#N/A` as a COM error value.
const NOT_AVAILABLE: i32 = 0x800A_07FA_u32 as i32;

/// The clocks of this thread. They outlive one server object: Excel may let go of the last topic of a formula, and
/// of the object with it, before it connects the topic of the changed formula.
struct Clocks {
    server: RefCell<Server>,
    excel: RefCell<Option<IRTDUpdateEvent>>,
    looked: Cell<Instant>,
    timer: Cell<usize>,
}

thread_local! {
    static CLOCKS: Rc<Clocks> = Rc::new(Clocks {
        server: RefCell::default(), excel: RefCell::default(), looked: Cell::new(Instant::now()), timer: Cell::new(0),
    });
}

impl Clocks {
    fn look(&self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.looked.replace(now));
        // Excel can call back into the server while it is told.
        if self.server.borrow_mut().advance(elapsed)
            && let Some(excel) = self.excel.borrow().clone()
        {
            // SAFETY: the interface is Excel's own, called on the thread that it was given on.
            let _ = unsafe { excel.UpdateNotify() };
        }
    }

    fn start(&self, excel: Option<IRTDUpdateEvent>) -> bool {
        self.look();
        *self.excel.borrow_mut() = excel;
        if self.timer.get() == 0 {
            // SAFETY: a timer without a window calls `on_timer` with this thread's messages.
            self.timer.set(unsafe { SetTimer(None, 0, LOOK, Some(on_timer)) });
        }
        self.timer.get() != 0
    }

    fn stop(&self) {
        *self.excel.borrow_mut() = None;
        let timer = self.timer.replace(0);
        if timer != 0 {
            // SAFETY: the timer is this thread's own.
            let _ = unsafe { KillTimer(None, timer) };
        }
    }
}

unsafe extern "system" fn on_timer(_: HWND, _: u32, _: usize, _: u32) {
    let _ = CLOCKS.try_with(|clocks| clocks.look());
}

#[implement(IRtdServer, Agile = false)]
struct Clock {
    clocks: Weak<Clocks>,
}

/// One text of the topic. Excel sends texts; a macro that calls the server may send numbers.
unsafe fn text(array: *const SAFEARRAY, index: i32) -> Option<String> {
    let mut value = VARIANT::default();
    // SAFETY: the array holds variants, checked by the caller, and the index is within its bounds.
    unsafe {
        SafeArrayGetElement(array, &index, (&raw mut value).cast()).ok()?;
        if value.vt() != VT_BSTR {
            let from = value.clone();
            VariantChangeType(&mut value, &from, VAR_CHANGE_FLAGS(0), VT_BSTR).ok()?;
        }
    }
    // SAFETY: the type was checked, or asked for.
    Some(unsafe { value.Anonymous.Anonymous.Anonymous.bstrVal.to_string() })
}

fn error_value(code: i32) -> VARIANT {
    let mut value = VARIANT::default();
    // SAFETY: an error variant is its type and its number.
    unsafe {
        let inner: &mut VARIANT_0_0 = &mut value.Anonymous.Anonymous;
        inner.vt = VT_ERROR;
        inner.Anonymous.scode = code;
    }
    value
}

impl Clock_Impl {
    fn clocks(&self) -> Result<Rc<Clocks>> {
        self.clocks.upgrade().ok_or_else(|| E_NOTIMPL.into())
    }

    fn connect(&self, topic: i32, strings: *mut SAFEARRAY) -> Result<VARIANT> {
        if strings.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let clocks = self.clocks()?;
        // SAFETY: Excel hands over a live array of variants with one dimension.
        let texts: Option<Vec<_>> = unsafe {
            let (first, last) = (SafeArrayGetLBound(strings, 1)?, SafeArrayGetUBound(strings, 1)?);
            (first..=last).map(|index| text(strings, index)).collect()
        };
        let tick = texts.and_then(|texts| clocks.server.borrow_mut().connect(topic, &texts));
        // As Excel shows a server that is not there.
        Ok(tick.map_or_else(|| error_value(NOT_AVAILABLE), |tick| VARIANT::from(tick as f64)))
    }

    /// Two rows, the topics above their values, and a column for each.
    fn refresh(&self) -> Result<(i32, *mut SAFEARRAY)> {
        let updates = self.clocks()?.server.borrow_mut().refresh();
        let bound = |elements: usize| SAFEARRAYBOUND { cElements: elements as u32, lLbound: 0 };
        // SAFETY: the array is new, and every element is put within the bounds it was made with.
        unsafe {
            let array = SafeArrayCreate(VT_VARIANT, 2, [bound(2), bound(updates.len())].as_ptr());
            if array.is_null() {
                return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into());
            }
            for (column, (topic, update)) in updates.iter().enumerate() {
                let value = match update {
                    Update::Tick(tick) => VARIANT::from(*tick as f64),
                    Update::Replaced => error_value(NOT_AVAILABLE),
                };
                SafeArrayPutElement(array, [0, column as i32].as_ptr(), (&raw const *(&VARIANT::from(*topic))).cast())?;
                SafeArrayPutElement(array, [1, column as i32].as_ptr(), (&raw const value).cast())?;
            }
            Ok((updates.len() as i32, array))
        }
    }
}

fn answer(done: Result<()>) -> HRESULT {
    done.map_or_else(|error| error.code(), |()| S_OK)
}

impl IRtdServer_Impl for Clock_Impl {
    unsafe fn ServerStart(&self, callback: *mut c_void, result: *mut i32) -> HRESULT {
        if result.is_null() {
            return E_POINTER;
        }
        // SAFETY: Excel's callback is a live interface of this type; the clone keeps it alive.
        let excel = unsafe { IRTDUpdateEvent::from_raw_borrowed(&callback) }.cloned();
        answer(self.clocks().map(|clocks| unsafe { *result = i32::from(clocks.start(excel)) }))
    }

    unsafe fn ConnectData(&self, topic: i32, strings: *mut *mut SAFEARRAY, fresh: *mut VARIANT_BOOL, result: *mut VARIANT) -> HRESULT {
        if strings.is_null() || fresh.is_null() || result.is_null() {
            return E_POINTER;
        }
        // SAFETY: the pointers were checked; the result is Excel's to fill.
        answer(unsafe {
            self.connect(topic, *strings).map(|value| {
                *fresh = VARIANT_TRUE;
                result.write(value);
            })
        })
    }

    unsafe fn RefreshData(&self, count: *mut i32, result: *mut *mut SAFEARRAY) -> HRESULT {
        if count.is_null() || result.is_null() {
            return E_POINTER;
        }
        // SAFETY: the pointers were checked, and Excel takes the array.
        answer(self.refresh().map(|(columns, array)| unsafe { (*count, *result) = (columns, array) }))
    }

    unsafe fn DisconnectData(&self, topic: i32) -> HRESULT {
        answer(self.clocks().map(|clocks| {
            clocks.look();
            clocks.server.borrow_mut().disconnect(topic);
        }))
    }

    unsafe fn Heartbeat(&self, result: *mut i32) -> HRESULT {
        if result.is_null() {
            return E_POINTER;
        }
        // SAFETY: checked above.
        unsafe { *result = 1 };
        S_OK
    }

    unsafe fn ServerTerminate(&self) -> HRESULT {
        answer(self.clocks().map(|clocks| clocks.stop()))
    }
}

/// The members of `IRtdServer` by the numbers of Excel's type library, for a program that calls by number.
const MEMBERS: [(&str, i32); 6] =
    [("ServerStart", 10), ("ConnectData", 11), ("RefreshData", 12), ("DisconnectData", 13), ("Heartbeat", 14), ("ServerTerminate", 15)];

/// What an argument by number holds, whether it is the value or stands somewhere else.
unsafe fn plain(value: &VARIANT) -> &VARIANT {
    // SAFETY: a variant of this type points at another that lives as long.
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        if inner.vt.0 == VT_VARIANT.0 | VT_BYREF.0 { &*inner.Anonymous.pvarVal } else { value }
    }
}

unsafe fn number(value: &VARIANT) -> Result<i32> {
    let mut number = VARIANT::default();
    // SAFETY: both variants are live, and the type is asked for before the field is read.
    unsafe {
        VariantChangeType(&mut number, plain(value), VAR_CHANGE_FLAGS(0), VT_I4)?;
        Ok(number.Anonymous.Anonymous.Anonymous.lVal)
    }
}

unsafe fn array(value: &VARIANT) -> Result<*mut SAFEARRAY> {
    // SAFETY: the type says which field holds the array.
    unsafe {
        let inner = &plain(value).Anonymous.Anonymous;
        match inner.vt.0 {
            kind if kind == VT_ARRAY.0 | VT_VARIANT.0 => Ok(inner.Anonymous.parray),
            kind if kind == VT_ARRAY.0 | VT_VARIANT.0 | VT_BYREF.0 => Ok(*inner.Anonymous.pparray),
            _ => Err(E_INVALIDARG.into()),
        }
    }
}

/// Fills an argument that takes an answer.
unsafe fn fill(target: &VARIANT, value: i32) {
    // SAFETY: a variant of a type by reference points at a live value of that type.
    unsafe {
        let inner = &target.Anonymous.Anonymous;
        match inner.vt.0 {
            kind if kind == VT_BYREF.0 | VT_I4.0 => inner.Anonymous.plVal.write(value),
            kind if kind == VT_BYREF.0 | windows::Win32::System::Variant::VT_BOOL.0 => inner.Anonymous.pboolVal.write(VARIANT_BOOL(value as i16)),
            kind if kind == VT_BYREF.0 | VT_VARIANT.0 => inner.Anonymous.pvarVal.write(VARIANT::from(value)),
            _ => {}
        }
    }
}

fn array_value(array: *mut SAFEARRAY) -> VARIANT {
    let mut value = VARIANT::default();
    // SAFETY: the variant takes the new array.
    unsafe {
        let inner: &mut VARIANT_0_0 = &mut value.Anonymous.Anonymous;
        inner.vt.0 = VT_ARRAY.0 | VT_VARIANT.0;
        inner.Anonymous.parray = array;
    }
    value
}

impl IDispatch_Impl for Clock_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        Err(E_NOTIMPL.into())
    }

    fn GetIDsOfNames(&self, _: *const GUID, names: *const PCWSTR, count: u32, _: u32, ids: *mut i32) -> Result<()> {
        if names.is_null() || ids.is_null() || count == 0 {
            return Err(E_POINTER.into());
        }
        // SAFETY: the caller hands over `count` names and as many places; only the first names a member.
        unsafe {
            let name = (*names).to_string().unwrap_or_default();
            let found = MEMBERS.iter().find(|member| member.0.eq_ignore_ascii_case(&name));
            for index in 0..count as usize {
                *ids.add(index) = -1;
            }
            *ids = found.ok_or(DISP_E_UNKNOWNNAME)?.1;
        }
        if count == 1 { Ok(()) } else { Err(DISP_E_UNKNOWNNAME.into()) }
    }

    fn Invoke(
        &self, member: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, parameters: *const DISPPARAMS, result: *mut VARIANT,
        _: *mut EXCEPINFO, _: *mut u32,
    ) -> Result<()> {
        if parameters.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: the caller's arguments live for the call and stand in the reverse order.
        let value = unsafe {
            let given = &*parameters;
            let arguments = if given.cArgs == 0 { &[] } else { std::slice::from_raw_parts(given.rgvarg, given.cArgs as usize) };
            match (member, arguments) {
                (10, [callback]) => {
                    let excel = {
                        // Excel hands its callback over as a dispatch object; another program may give the plain one.
                        let given = plain(callback);
                        IDispatch::try_from(given).and_then(|excel| excel.cast::<IRTDUpdateEvent>())
                            .or_else(|_| IUnknown::try_from(given).and_then(|excel| excel.cast::<IRTDUpdateEvent>()))
                            .ok()
                    };
                    VARIANT::from(i32::from(self.clocks()?.start(excel)))
                }
                (11, [fresh, strings, topic]) => {
                    let value = self.connect(number(topic)?, array(strings)?)?;
                    fill(fresh, -1);
                    value
                }
                (12, [count]) => {
                    let (columns, array) = self.refresh()?;
                    fill(count, columns);
                    array_value(array)
                }
                (13, [topic]) => {
                    self.DisconnectData(number(topic)?).ok()?;
                    VARIANT::default()
                }
                (14, []) => VARIANT::from(1i32),
                (15, []) => {
                    self.ServerTerminate().ok()?;
                    VARIANT::default()
                }
                (10..=15, _) => return Err(DISP_E_BADPARAMCOUNT.into()),
                _ => return Err(DISP_E_MEMBERNOTFOUND.into()),
            }
        };
        if !result.is_null() {
            // SAFETY: the caller's place for the answer.
            unsafe { result.write(value) };
        }
        Ok(())
    }
}

#[implement(IClassFactory, Agile = false)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<'_, IUnknown>, interface: *const GUID, object: *mut *mut c_void) -> Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let server: IRtdServer = CLOCKS.with(|clocks| Clock { clocks: Rc::downgrade(clocks) }).into();
        // SAFETY: COM's own arguments.
        unsafe { server.query(interface, object).ok() }
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

/// # Safety
/// COM's own arguments.
#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(class: *const GUID, interface: *const GUID, object: *mut *mut c_void) -> HRESULT {
    if class.is_null() || interface.is_null() || object.is_null() {
        return E_POINTER;
    }
    // SAFETY: checked above.
    unsafe {
        *object = std::ptr::null_mut();
        if *class != CLASS {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        IClassFactory::from(Factory).query(interface, object)
    }
}

/// The timer's function is in this file, and Excel starts the clock again at any time: it stays loaded.
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows::{
        Win32::{
            System::{
                Com::{CLSCTX_INPROC_SERVER, CLSIDFromProgID, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx},
                Ole::{SafeArrayCreateVector, SafeArrayDestroy},
            },
            System::Variant::VT_R8,
            UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW},
        },
        core::HSTRING,
    };

    /// Excel's side: how often it was told.
    #[implement(IRTDUpdateEvent, Agile = false)]
    struct Excel {
        told: Rc<Cell<u32>>,
    }

    impl IRTDUpdateEvent_Impl for Excel_Impl {
        unsafe fn UpdateNotify(&self) -> HRESULT {
            self.told.set(self.told.get() + 1);
            S_OK
        }
        unsafe fn HeartbeatInterval(&self, _: *mut i32) -> HRESULT {
            E_NOTIMPL
        }
        unsafe fn SetHeartbeatInterval(&self, _: i32) -> HRESULT {
            E_NOTIMPL
        }
        unsafe fn Disconnect(&self) -> HRESULT {
            S_OK
        }
    }

    impl IDispatch_Impl for Excel_Impl {
        fn GetTypeInfoCount(&self) -> Result<u32> {
            Ok(0)
        }
        fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
            Err(E_NOTIMPL.into())
        }
        fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn Invoke(
            &self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32,
        ) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
    }

    fn array_of(texts: &[&str]) -> *mut SAFEARRAY {
        unsafe {
            let array = SafeArrayCreateVector(VT_VARIANT, 0, texts.len() as u32);
            for (index, text) in texts.iter().enumerate() {
                SafeArrayPutElement(array, &(index as i32), (&raw const *(&VARIANT::from(*text))).cast()).unwrap();
            }
            array
        }
    }

    /// A number, or `None` for `#N/A`.
    fn shown(value: &VARIANT) -> Option<f64> {
        unsafe {
            let inner = &value.Anonymous.Anonymous;
            match inner.vt {
                VT_R8 => Some(inner.Anonymous.dblVal),
                VT_ERROR if inner.Anonymous.scode == NOT_AVAILABLE => None,
                other => panic!("{other:?}"),
            }
        }
    }

    fn connect(server: &IRtdServer, topic: i32, texts: &[&str]) -> Option<f64> {
        let (mut array, mut fresh, mut value) = (array_of(texts), VARIANT_BOOL(0), VARIANT::default());
        unsafe {
            server.ConnectData(topic, &mut array, &mut fresh, &mut value).ok().unwrap();
            SafeArrayDestroy(array).unwrap();
        }
        assert_eq!(fresh, VARIANT_TRUE);
        shown(&value)
    }

    fn refresh(server: &IRtdServer) -> Vec<(i32, f64)> {
        let (mut count, mut array) = (0, std::ptr::null_mut());
        unsafe {
            server.RefreshData(&mut count, &mut array).ok().unwrap();
            let read = |row, column| {
                let mut value = VARIANT::default();
                SafeArrayGetElement(array, [row, column].as_ptr(), (&raw mut value).cast()).unwrap();
                value
            };
            let found = (0..count).map(|column| (number(&read(0, column)).unwrap(), shown(&read(1, column)).unwrap())).collect();
            SafeArrayDestroy(array).unwrap();
            found
        }
    }

    fn messages_until(done: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            let mut message = MSG::default();
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        false
    }

    fn drive(server: &IRtdServer) {
        let told = Rc::new(Cell::new(0));
        let excel: IRTDUpdateEvent = Excel { told: told.clone() }.into();
        let mut started = 0;
        unsafe { server.ServerStart(excel.as_raw(), &mut started).ok().unwrap() };
        assert_eq!(started, 1);
        assert_eq!(connect(server, 1, &["m", "tick", "50", "TRUE", "0", "0"]), Some(0.0));
        // One call for each tick, however long Excel takes to fetch it.
        assert!(messages_until(|| told.get() == 1));
        std::thread::sleep(Duration::from_millis(100));
        messages_until(|| true);
        assert_eq!((told.get(), refresh(server)), (1, vec![(1, 1.0)]));
        assert!(messages_until(|| told.get() == 2));
        assert_eq!(refresh(server), [(1, 2.0)]);
        // Paused, then one step by hand: a new topic each time.
        assert_eq!(connect(server, 2, &["m", "tick", "50", "FALSE", "0", "0"]), Some(2.0));
        unsafe { server.DisconnectData(1).ok().unwrap() };
        assert_eq!(connect(server, 3, &["m", "tick", "50", "FALSE", "1", "0"]), Some(3.0));
        unsafe { server.DisconnectData(2).ok().unwrap() };
        assert_eq!(connect(server, 4, &["m", "other"]), None);
        unsafe { server.DisconnectData(4).ok().unwrap() };
        // The topic goes, and the object with it, before the changed formula connects again.
        unsafe {
            server.DisconnectData(3).ok().unwrap();
            server.ServerTerminate().ok().unwrap();
            server.ServerStart(excel.as_raw(), &mut started).ok().unwrap();
        }
        assert_eq!(connect(server, 5, &["m", "tick", "50", "FALSE", "2", "0"]), Some(4.0));
        assert_eq!(connect(server, 6, &["m", "tick", "50", "FALSE", "2", "1"]), Some(0.0));
        // The same through the numbers of the members.
        let by_number: IDispatch = server.cast().unwrap();
        let mut fresh = VARIANT_BOOL(0);
        let mut place = VARIANT::default();
        unsafe {
            let inner: &mut VARIANT_0_0 = &mut place.Anonymous.Anonymous;
            inner.vt.0 = VT_BYREF.0 | windows::Win32::System::Variant::VT_BOOL.0;
            inner.Anonymous.pboolVal = &mut fresh;
        }
        let mut arguments = [place, array_value(array_of(&["n", "tick", "1", "FALSE"])), VARIANT::from(7)];
        let parameters = DISPPARAMS { rgvarg: arguments.as_mut_ptr(), cArgs: 3, ..Default::default() };
        let mut value = VARIANT::default();
        unsafe {
            by_number.Invoke(11, &GUID::zeroed(), 0, DISPATCH_FLAGS(1), &parameters, Some(&mut value), None, None).unwrap();
            server.ServerTerminate().ok().unwrap();
        }
        assert_eq!((fresh, shown(&value)), (VARIANT_TRUE, Some(0.0)));
        // Excel starts the server by number too, with its callback as a dispatch object. A plain one is as good.
        for (topic, callback) in [(8, VARIANT::from(excel.cast::<IDispatch>().unwrap())), (9, VARIANT::from(excel.cast::<IUnknown>().unwrap()))] {
            let before = told.get();
            let mut arguments = [callback];
            let parameters = DISPPARAMS { rgvarg: arguments.as_mut_ptr(), cArgs: 1, ..Default::default() };
            unsafe { by_number.Invoke(10, &GUID::zeroed(), 0, DISPATCH_FLAGS(1), &parameters, Some(&mut value), None, None).unwrap() };
            connect(server, topic, &["c", "tick", "50", "TRUE", "0", "0"]);
            assert!(messages_until(|| told.get() > before), "topic {topic}");
            unsafe {
                server.DisconnectData(topic).ok().unwrap();
                server.ServerTerminate().ok().unwrap();
            }
        }
    }

    /// Native-only: COM and window messages.
    #[test]
    fn excel_gets_one_call_for_each_tick_and_steps_keep_the_count() {
        let mut factory = std::ptr::null_mut();
        let server: IRtdServer = unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            DllGetClassObject(&CLASS, &IClassFactory::IID, &mut factory).ok().unwrap();
            IClassFactory::from_raw(factory).CreateInstance(None).unwrap()
        };
        drive(&server);
    }

    /// Native-only. Through the registry, as Excel finds it: register `calc_clock_addin.dll` first. It writes to the
    /// registry of whoever runs it, so nothing runs it by itself.
    #[test]
    #[ignore = "needs the registered add-in"]
    fn the_registered_clock_answers_by_its_name() {
        let server: IRtdServer = unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let class = CLSIDFromProgID(&HSTRING::from(calc_clock::PROG_ID)).unwrap();
            CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER).unwrap()
        };
        drive(&server);
    }
}

//! The COM side of the one RTD client (calc_xll_host::rtd): servers made from the registry and
//! driven through IRtdServer, ported from rtd.cpp at ef34ca50. The client, the server lifecycle, the
//! throttle and the heartbeat live in calc-xll-host, shared with the add-in transport off Windows.
use crate::{
    addins::native::registry_string,
    interfaces::{IRTDUpdateEvent, IRTDUpdateEvent_Impl, IRtdServer},
    values,
};
use calc_object_model::{AutoError, AutoValue};
use calc_value::CalcValue;
use calc_xll_abi::AddinScreen;
use calc_xll_host::{RtdNotices, RtdServerObject, RtdServerSource, rtd::RefreshColumn};
use std::{ptr, sync::Arc};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, Ole::*, Registry::HKEY_CLASSES_ROOT, Variant::*},
    },
    core::{GUID, HRESULT, Interface, PCWSTR, implement, w},
};

type Result<T> = std::result::Result<T, AutoError>;
/// The HRESULT the client sees for a COM-side failure.
fn code(error: AutoError) -> i32 {
    crate::runtime::error(&error, ptr::null_mut()).0
}
// windows::implement's default agile implementation supplies IMarshal through the system
// free-threaded marshaler. This sink holds only the client's atomic notices, never an STA pointer.
#[implement(IRTDUpdateEvent)]
struct UpdateSink {
    notices: Arc<RtdNotices>,
}
impl IRTDUpdateEvent_Impl for UpdateSink_Impl {
    unsafe fn UpdateNotify(&self) -> HRESULT {
        self.notices.update_notify();
        S_OK
    }
    unsafe fn HeartbeatInterval(&self, result: *mut i32) -> HRESULT {
        if result.is_null() {
            return E_POINTER;
        }
        unsafe {
            *result = self.notices.heartbeat_interval();
        }
        S_OK
    }
    unsafe fn SetHeartbeatInterval(&self, value: i32) -> HRESULT {
        match self.notices.set_heartbeat_interval(value) {
            Ok(()) => S_OK,
            Err(code) => HRESULT(code),
        }
    }
    unsafe fn Disconnect(&self) -> HRESULT {
        self.notices.disconnect();
        S_OK
    }
}
impl IDispatch_Impl for UpdateSink_Impl {
    fn GetTypeInfoCount(&self) -> windows::core::Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> windows::core::Result<ITypeInfo> {
        Err(windows::core::Error::from_hresult(E_NOTIMPL))
    }
    fn GetIDsOfNames(
        &self,
        _: *const GUID,
        names: *const PCWSTR,
        count: u32,
        _: u32,
        ids: *mut i32,
    ) -> windows::core::Result<()> {
        if names.is_null() || ids.is_null() {
            return Err(windows::core::Error::from_hresult(E_POINTER));
        }
        let descriptor = calc_object_model::Descriptor::get();
        let id = crate::runtime::id("IRTDUpdateEvent");
        for i in 0..count as usize {
            let name = unsafe { (*names.add(i)).to_string() }?;
            let dispid = descriptor
                .dispid_of(id, &name)
                .ok_or_else(|| windows::core::Error::from_hresult(DISP_E_UNKNOWNNAME))?;
            unsafe {
                *ids.add(i) = dispid;
            }
        }
        Ok(())
    }
    fn Invoke(
        &self,
        dispid: i32,
        _: *const GUID,
        _: u32,
        flags: DISPATCH_FLAGS,
        params: *const DISPPARAMS,
        result: *mut VARIANT,
        _: *mut EXCEPINFO,
        _: *mut u32,
    ) -> windows::core::Result<()> {
        let descriptor = calc_object_model::Descriptor::get();
        let interface = crate::runtime::id("IRTDUpdateEvent");
        let member = descriptor
            .members(interface)
            .into_iter()
            .find(|m| {
                m.dispid == dispid
                    && match m.invoke {
                        calc_object_model::InvokeKind::Get => flags.0 & DISPATCH_PROPERTYGET.0 != 0,
                        calc_object_model::InvokeKind::Put => flags.0 & DISPATCH_PROPERTYPUT.0 != 0,
                        _ => flags.0 & DISPATCH_METHOD.0 != 0,
                    }
            })
            .ok_or_else(|| windows::core::Error::from_hresult(DISP_E_MEMBERNOTFOUND))?;
        match member.name.as_str() {
            "UpdateNotify" => unsafe { self.UpdateNotify() }.ok(),
            "Disconnect" => unsafe { self.Disconnect() }.ok(),
            "HeartbeatInterval" if member.invoke == calc_object_model::InvokeKind::Get => {
                if result.is_null() {
                    return Err(windows::core::Error::from_hresult(E_POINTER));
                }
                unsafe {
                    result.write(VARIANT::from(self.notices.heartbeat_interval()));
                }
                Ok(())
            }
            "HeartbeatInterval" => {
                if params.is_null()
                    || unsafe { (*params).cArgs } != 1
                    || unsafe { (*params).rgvarg }.is_null()
                {
                    return Err(windows::core::Error::from_hresult(DISP_E_BADPARAMCOUNT));
                }
                let value = values::from_variant(&values::NoObjects, unsafe { &*(*params).rgvarg })
                    .map_err(com_error)?;
                unsafe {
                    self.SetHeartbeatInterval(values::number(&value).map_err(com_error)? as i32)
                }
                .ok()
            }
            _ => Err(windows::core::Error::from_hresult(DISP_E_MEMBERNOTFOUND)),
        }
    }
}
fn com_error(error: AutoError) -> windows::core::Error {
    windows::core::Error::from_hresult(crate::runtime::error(&error, ptr::null_mut()))
}

/// Servers are COM classes: the ProgID's registered CLSID, created in or out of process.
pub(crate) struct ComServers;
impl RtdServerSource for ComServers {
    fn create(&mut self, progid: &str) -> std::result::Result<Box<dyn RtdServerObject>, i32> {
        // Read exact mappings. CLSIDFromProgID may create OLE1 mappings for unknown names.
        let clsid = registry_string(HKEY_CLASSES_ROOT, &format!("{progid}\\CLSID"), None)
            .ok_or(REGDB_E_CLASSNOTREG.0)?;
        #[cfg(feature = "xll")]
        if let Some(library) = registry_string(HKEY_CLASSES_ROOT, &format!("CLSID\\{clsid}\\InprocServer32"), None) {
            calc_xll_host::prepare_com_library(std::path::Path::new(&library));
        }
        let wide: Vec<_> = clsid.encode_utf16().chain(Some(0)).collect();
        let clsid = unsafe { CLSIDFromString(PCWSTR(wide.as_ptr())) }.map_err(|e| e.code().0)?;
        let _screen = AddinScreen::addin();
        let object = unsafe {
            CoCreateInstance::<_, IRtdServer>(
                &clsid,
                None,
                CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER,
            )
        }
        .map_err(|e| e.code().0)?;
        Ok(Box::new(ComServer::new(object)))
    }
}
/// One IRtdServer, with the update sink it was started with.
pub(crate) struct ComServer {
    object: IRtdServer,
    sink: Option<IRTDUpdateEvent>,
    /// The server answers these two only through IDispatch, as pywin32's servers do. Excel 2010 is
    /// reported to show such a server's values; how Excel calls a server is not measured here.
    through_dispatch: bool,
}
impl ComServer {
    pub(crate) fn new(object: IRtdServer) -> Self {
        Self { object, sink: None, through_dispatch: false }
    }

    /// Calls a member of IRtdServer through IDispatch; `arguments` are in the order of its declaration. A server may have
    /// its own number for the member (pywin32's do); `dispid` is the one in Excel's type library.
    fn ask(&self, name: PCWSTR, dispid: i32, arguments: &mut [VARIANT]) -> windows::core::Result<VARIANT> {
        arguments.reverse();
        let params = DISPPARAMS {
            rgvarg: arguments.as_mut_ptr(),
            rgdispidNamedArgs: ptr::null_mut(),
            cArgs: arguments.len() as u32,
            cNamedArgs: 0,
        };
        let server: IDispatch = self.object.cast()?;
        let mut own = dispid;
        let dispid = match unsafe { server.GetIDsOfNames(&GUID::zeroed(), &name, 1, 0, &mut own) } {
            Ok(()) => own,
            Err(_) => dispid,
        };
        let mut answer = VARIANT::default();
        unsafe { server.Invoke(dispid, &GUID::zeroed(), 0, DISPATCH_METHOD, &params, Some(&mut answer), None, None) }?;
        Ok(answer)
    }

    /// The strings go by value: a Python server's second result is written to the first argument that goes by reference,
    /// and that has to be GetNewValues.
    fn connect_through_dispatch(&self, topic: i32, strings: *mut SAFEARRAY) -> windows::core::Result<VARIANT> {
        let mut fresh = VARIANT_TRUE;
        // The strings stay the caller's.
        let mut arguments = std::mem::ManuallyDrop::new([
            VARIANT::from(topic),
            values::tagged(VT_ARRAY | VT_VARIANT, VARIANT_0_0_0 { parray: strings }),
            values::tagged(VT_BYREF | VT_BOOL, VARIANT_0_0_0 { pboolVal: &mut fresh }),
        ]);
        self.ask(w!("ConnectData"), CONNECT_DATA, &mut *arguments)
    }

    fn refresh_through_dispatch(&self) -> windows::core::Result<(i32, *mut SAFEARRAY)> {
        let mut count = 0;
        let answer = self.ask(w!("RefreshData"), REFRESH_DATA, &mut [values::tagged(VT_BYREF | VT_I4, VARIANT_0_0_0 { plVal: &mut count })])?;
        if answer.vt() != VT_ARRAY | VT_VARIANT {
            return if answer.vt() == VT_EMPTY { Ok((count, ptr::null_mut())) } else { Err(DISP_E_TYPEMISMATCH.into()) };
        }
        // The caller owns the array now.
        let answer = std::mem::ManuallyDrop::new(answer);
        Ok((count, unsafe { answer.Anonymous.Anonymous.Anonymous.parray }))
    }
}

/// The dispatch identifiers of IRtdServer's ConnectData and RefreshData.
const CONNECT_DATA: i32 = 11;
const REFRESH_DATA: i32 = 12;

impl RtdServerObject for ComServer {
    fn server_start(&mut self, notices: &Arc<RtdNotices>) -> std::result::Result<i32, i32> {
        let _screen = AddinScreen::addin();
        let sink: IRTDUpdateEvent = UpdateSink {
            notices: notices.clone(),
        }
        .into();
        let mut started = 0;
        let result = unsafe { self.object.ServerStart(sink.as_raw(), &mut started) }.ok();
        self.sink = Some(sink);
        result.map_err(|e| e.code().0)?;
        Ok(started)
    }
    fn connect_data(
        &mut self,
        topic: i32,
        strings: &[String],
    ) -> std::result::Result<std::result::Result<CalcValue, i32>, i32> {
        let _screen = AddinScreen::addin();
        let mut array = unsafe { SafeArrayCreateVector(VT_VARIANT, 0, strings.len() as u32) };
        let owned = values::ArrayOwner::new(array).map_err(code)?;
        for (i, text) in strings.iter().enumerate() {
            let value = VARIANT::from(text.as_str());
            unsafe { SafeArrayPutElement(array, &(i as i32), (&value as *const VARIANT).cast()) }
                .map_err(|e| e.code().0)?;
        }
        let _ = owned.take();
        let mut initial = VARIANT::default();
        let mut fresh = -1i16;
        let mut result = if self.through_dispatch {
            Err(E_FAIL.into())
        } else {
            unsafe { self.object.ConnectData(topic, &mut array, &mut fresh, &mut initial) }.ok()
        };
        if result.is_err() {
            match self.connect_through_dispatch(topic, array) {
                Ok(value) => {
                    (self.through_dispatch, initial, result) = (true, value, Ok(()));
                }
                Err(why) if self.through_dispatch => result = Err(why),
                Err(_) => {}
            }
        }
        drop(values::ArrayOwner(array));
        result.map_err(|e| e.code().0)?;
        Ok(flatten(&initial).map_err(code))
    }
    fn refresh_data(&mut self) -> std::result::Result<Vec<RefreshColumn>, i32> {
        let _screen = AddinScreen::addin();
        let mut count = 0;
        let mut array = ptr::null_mut();
        let result = if self.through_dispatch {
            self.refresh_through_dispatch().map(|answer| (count, array) = answer)
        } else {
            unsafe { self.object.RefreshData(&mut count, &mut array) }.ok()
        };
        let owned = values::ArrayOwner(array);
        result.map_err(|e| e.code().0)?;
        if array.is_null() {
            if count == 0 {
                return Ok(Vec::new());
            }
            return Err(E_UNEXPECTED.0);
        }
        let (first, low, last, high) = unsafe { values::array_bounds(array) }.map_err(code)?;
        if i64::from(last) - i64::from(first) + 1 != 2
            || count < 0
            || i64::from(high) - i64::from(low) + 1 != i64::from(count)
        {
            return Err(DISP_E_TYPEMISMATCH.0);
        }
        let mut columns = Vec::new();
        for column in low..=high {
            let topic = (|| {
                let topic_value = unsafe { values::array_element(array, first, column)? };
                // Servers give a topic ID as any number type; PyXLL's is no VT_I4.
                let mut whole = VARIANT::default();
                unsafe { VariantChangeType(&mut whole, &topic_value, VAR_CHANGE_FLAGS(0), VT_I4) }.map_err(|e| {
                    calc_xll_abi::log(|| format!("RTD topic of type {:?}", topic_value.vt()));
                    AutoError::Status(e.code().0)
                })?;
                let AutoValue::I4(topic) = values::from_variant(&values::NoObjects, &whole)? else {
                    return values::mismatch();
                };
                Ok(topic)
            })();
            match topic {
                Ok(topic) => {
                    let value = unsafe { values::array_element(array, first + 1, column) }
                        .and_then(|value| flatten(&value))
                        .map_err(code);
                    columns.push(Ok((topic, value)));
                }
                Err(error) => {
                    // The client stops the batch at this column, as the transport did.
                    columns.push(Err(code(error)));
                    break;
                }
            }
        }
        drop(owned);
        Ok(columns)
    }
    fn disconnect_data(&mut self, topic: i32) -> std::result::Result<(), i32> {
        let _screen = AddinScreen::addin();
        unsafe { self.object.DisconnectData(topic) }
            .ok()
            .map_err(|e| e.code().0)
    }
    fn heartbeat(&mut self) -> std::result::Result<i32, i32> {
        let _screen = AddinScreen::addin();
        let mut alive = 0;
        unsafe { self.object.Heartbeat(&mut alive) }
            .ok()
            .map_err(|e| e.code().0)?;
        Ok(alive)
    }
    fn server_terminate(&mut self) -> std::result::Result<(), i32> {
        let _screen = AddinScreen::addin();
        unsafe { self.object.ServerTerminate() }
            .ok()
            .map_err(|e| e.code().0)
    }
}
fn flatten(value: &VARIANT) -> Result<CalcValue> {
    if value.vt().0 & VT_BYREF.0 != 0 {
        return values::mismatch();
    }
    if value.vt() == VT_ARRAY | VT_VARIANT {
        return Ok(CalcValue::error(calc_value::WorksheetErrorCode::NA));
    }
    if value.vt() == VT_DECIMAL {
        // AutoValue has no decimal; the cell holds a double, as in Excel.
        let mut double = VARIANT::default();
        unsafe { VariantChangeType(&mut double, value, VAR_CHANGE_FLAGS(0), VT_R8) }
            .map_err(|e| AutoError::Status(e.code().0))?;
        return flatten_auto(&values::from_variant(&values::NoObjects, &double)?);
    }
    flatten_auto(&values::from_variant(&values::NoObjects, value)?)
}
fn flatten_auto(value: &AutoValue) -> Result<CalcValue> {
    if matches!(value, AutoValue::Array(_)) {
        return Ok(CalcValue::error(calc_value::WorksheetErrorCode::NA));
    }
    match value {
        // Plain numbers in Excel, as `calc_xll_host::rtd::rtd_value` has it.
        AutoValue::Date(serial) => values::to_calc(&AutoValue::R8(*serial)),
        AutoValue::Currency(scaled) => {
            values::to_calc(&AutoValue::R8(*scaled as f64 / 10_000.0))
        }
        AutoValue::Empty
        | AutoValue::Null
        | AutoValue::I2(_)
        | AutoValue::I4(_)
        | AutoValue::R4(_)
        | AutoValue::R8(_)
        | AutoValue::Text(_)
        | AutoValue::Bool(_)
        | AutoValue::Error(_) => values::to_calc(value),
        _ => values::mismatch(),
    }
}

#[cfg(test)]
#[derive(Default)]
struct FixtureState {
    unknown: std::cell::Cell<bool>,
    /// ConnectData and RefreshData fail when called directly and answer through IDispatch.
    dispatch_only: std::cell::Cell<bool>,
    calls: std::cell::RefCell<Vec<(i32, i32)>>,
}
#[cfg(test)]
#[implement(IRtdServer, Agile = false)]
struct QueuedServer {
    state: std::rc::Rc<FixtureState>,
}
#[cfg(test)]
impl crate::interfaces::IRtdServer_Impl for QueuedServer_Impl {
    unsafe fn ServerStart(&self, _: *mut std::ffi::c_void, result: *mut i32) -> HRESULT {
        if result.is_null() {
            return E_POINTER;
        }
        unsafe {
            *result = 1;
        }
        S_OK
    }
    unsafe fn ConnectData(
        &self,
        topic: i32,
        _: *mut *mut SAFEARRAY,
        fresh: *mut i16,
        result: *mut VARIANT,
    ) -> HRESULT {
        if self.state.dispatch_only.get() {
            return E_FAIL;
        }
        if fresh.is_null() || result.is_null() {
            return E_POINTER;
        }
        self.state.calls.borrow_mut().push((1, topic));
        unsafe {
            *fresh = -1;
            result.write(VARIANT::from(f64::from(topic) * 11.0));
        }
        S_OK
    }
    unsafe fn RefreshData(&self, count: *mut i32, result: *mut *mut SAFEARRAY) -> HRESULT {
        if self.state.dispatch_only.get() {
            return E_FAIL;
        }
        if count.is_null() || result.is_null() {
            return E_POINTER;
        }
        let bounds = [
            SAFEARRAYBOUND {
                cElements: 2,
                lLbound: 0,
            },
            SAFEARRAYBOUND {
                cElements: 3,
                lLbound: 0,
            },
        ];
        let array = unsafe { SafeArrayCreate(VT_VARIANT, 2, bounds.as_ptr()) };
        let owned = match values::ArrayOwner::new(array) {
            Ok(a) => a,
            Err(e) => return HRESULT(e.number()),
        };
        for column in 0..3i32 {
            let topic = if self.state.unknown.get() && column == 0 {
                4
            } else {
                column + 1
            };
            let topic_value = VARIANT::from(topic);
            let value = VARIANT::from(11.0 * f64::from(column + 1));
            if let Err(e) = unsafe {
                SafeArrayPutElement(
                    array,
                    [0, column].as_ptr(),
                    (&topic_value as *const VARIANT).cast(),
                )
            } {
                return e.code();
            }
            if let Err(e) = unsafe {
                SafeArrayPutElement(
                    array,
                    [1, column].as_ptr(),
                    (&value as *const VARIANT).cast(),
                )
            } {
                return e.code();
            }
        }
        unsafe {
            *count = 3;
            *result = owned.take();
        }
        S_OK
    }
    unsafe fn DisconnectData(&self, topic: i32) -> HRESULT {
        self.state.calls.borrow_mut().push((2, topic));
        S_OK
    }
    unsafe fn Heartbeat(&self, result: *mut i32) -> HRESULT {
        if result.is_null() {
            return E_POINTER;
        }
        unsafe {
            *result = 1;
        }
        S_OK
    }
    unsafe fn ServerTerminate(&self) -> HRESULT {
        self.state.calls.borrow_mut().push((3, 0));
        S_OK
    }
}
#[cfg(test)]
impl IDispatch_Impl for QueuedServer_Impl {
    fn GetTypeInfoCount(&self) -> windows::core::Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> windows::core::Result<ITypeInfo> {
        Err(windows::core::Error::from_hresult(E_NOTIMPL))
    }
    fn GetIDsOfNames(
        &self,
        _: *const GUID,
        _: *const PCWSTR,
        _: u32,
        _: u32,
        _: *mut i32,
    ) -> windows::core::Result<()> {
        Err(windows::core::Error::from_hresult(E_NOTIMPL))
    }
    fn Invoke(
        &self,
        dispid: i32,
        _: *const GUID,
        _: u32,
        _: DISPATCH_FLAGS,
        params: *const DISPPARAMS,
        result: *mut VARIANT,
        _: *mut EXCEPINFO,
        _: *mut u32,
    ) -> windows::core::Result<()> {
        use crate::interfaces::IRtdServer_Impl as _;
        if !self.state.dispatch_only.get() {
            return Err(windows::core::Error::from_hresult(E_NOTIMPL));
        }
        self.state.dispatch_only.set(false);
        let params = unsafe { &*params };
        let arguments = unsafe { std::slice::from_raw_parts(params.rgvarg, params.cArgs as usize) };
        let value = |at: usize| unsafe { &arguments[at].Anonymous.Anonymous.Anonymous };
        let done = match dispid {
            CONNECT_DATA => unsafe {
                let topic = i32::try_from(&arguments[2])?;
                let mut strings = value(1).parray;
                self.ConnectData(topic, &mut strings, value(0).pboolVal.cast(), result)
            },
            REFRESH_DATA => unsafe {
                let mut array = ptr::null_mut();
                let done = self.RefreshData(value(0).plVal, &mut array);
                result.write(values::tagged(VT_ARRAY | VT_VARIANT, VARIANT_0_0_0 { parray: array }));
                done
            },
            _ => DISP_E_MEMBERNOTFOUND,
        };
        self.state.dispatch_only.set(true);
        done.ok()
    }
}
#[cfg(test)]
struct QueuedSource(std::rc::Rc<FixtureState>);
#[cfg(test)]
impl RtdServerSource for QueuedSource {
    fn create(&mut self, progid: &str) -> std::result::Result<Box<dyn RtdServerObject>, i32> {
        if progid != "fixture" {
            return Err(REGDB_E_CLASSNOTREG.0);
        }
        Ok(Box::new(ComServer::new(
            QueuedServer {
                state: self.0.clone(),
            }
            .into(),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_xll_host::RtdServers;
    use std::ffi::c_void;

    /// Native-only: retains the RTD transport's scalar-kind refusals and array-valued #N/A.
    #[test]
    fn rtd_topic_values_keep_the_existing_automation_kind_rules() {
        let missing = values::to_variant(&values::NoObjects, &AutoValue::Missing).unwrap();
        assert_eq!(
            flatten(&missing).unwrap_err(),
            AutoError::Status(DISP_E_TYPEMISMATCH.0)
        );
        // Excel gives a date, a currency and a decimal as plain numbers.
        for value in [AutoValue::Date(1.25), AutoValue::Currency(12500)] {
            let value = values::to_variant(&values::NoObjects, &value).unwrap();
            assert_eq!(flatten(&value).unwrap(), CalcValue::number(1.25));
        }
        let mut decimal = VARIANT::default();
        unsafe {
            VariantChangeType(
                &mut decimal,
                &VARIANT::from(1.25),
                VAR_CHANGE_FLAGS(0),
                VT_DECIMAL,
            )
        }
        .unwrap();
        assert_eq!(flatten(&decimal).unwrap(), CalcValue::number(1.25));
        let array =
            values::ArrayOwner::new(unsafe { SafeArrayCreateVector(VT_VARIANT, 0, 1) }).unwrap();
        let value = values::tagged(
            VT_ARRAY | VT_VARIANT,
            VARIANT_0_0_0 {
                parray: array.take(),
            },
        );
        assert_eq!(
            flatten(&value).unwrap(),
            CalcValue::error(calc_value::WorksheetErrorCode::NA)
        );
    }

    /// Native-only: drives IRtdServer's real COM vtable and two-dimensional SAFEARRAY refresh.
    #[test]
    fn obsolete_transport_updates_cannot_reach_a_reconnected_topic() {
        let state = std::rc::Rc::new(FixtureState::default());
        let mut servers = RtdServers::new(Box::new(QueuedSource(state.clone())));
        servers.set_throttle(0);
        assert_eq!(
            servers.connect("fixture", 1, &["old".into()]).unwrap(),
            CalcValue::number(11.)
        );
        servers.connect("fixture", 2, &["other".into()]).unwrap();
        servers.disconnect(1).unwrap();
        assert_eq!(
            servers.connect("fixture", 3, &["new".into()]).unwrap(),
            CalcValue::number(33.)
        );
        servers.notices("fixture").unwrap().update_notify();
        let mut values = Vec::new();
        servers
            .poll(|id, value| {
                values.push((id, value.clone()));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            values,
            [(2, CalcValue::number(22.)), (3, CalcValue::number(33.))]
        );
        assert_eq!(*state.calls.borrow(), vec![(1, 1), (1, 2), (2, 1), (1, 3)]);
        state.unknown.set(true);
        servers.notices("fixture").unwrap().update_notify();
        assert_eq!(servers.poll(|_, _| Ok(())).unwrap_err(), E_INVALIDARG.0);
        servers.close().unwrap();
    }

    /// Native-only: a server that answers only through IDispatch, as those of Python's pywin32 do.
    #[test]
    fn a_server_that_answers_only_through_dispatch_shows_its_values() {
        let state = std::rc::Rc::new(FixtureState::default());
        state.dispatch_only.set(true);
        let mut servers = RtdServers::new(Box::new(QueuedSource(state.clone())));
        servers.set_throttle(0);
        assert_eq!(servers.connect("fixture", 1, &["a".into()]).unwrap(), CalcValue::number(11.));
        assert_eq!(servers.connect("fixture", 2, &["b".into()]).unwrap(), CalcValue::number(22.));
        servers.connect("fixture", 3, &["c".into()]).unwrap();
        servers.notices("fixture").unwrap().update_notify();
        let mut values = Vec::new();
        servers
            .poll(|id, value| {
                values.push((id, value.clone()));
                Ok(())
            })
            .unwrap();
        assert_eq!(values.len(), 3);
        servers.close().unwrap();
    }

    /// Native-only: proves the update sink exposes IMarshal and admits cross-thread notifications.
    #[test]
    fn update_sink_is_free_threaded_and_disconnect_stops_notices() {
        let _apartment = crate::tests::Apartment::new();
        let notices = RtdNotices::new();
        let sink: IRTDUpdateEvent = UpdateSink {
            notices: notices.clone(),
        }
        .into();
        assert!(
            sink.cast::<windows::Win32::System::Com::Marshal::IMarshal>()
                .is_ok()
        );
        let raw = sink.as_raw() as usize;
        std::thread::spawn(move || unsafe {
            IRTDUpdateEvent::from_raw_borrowed(&(raw as *mut c_void))
                .unwrap()
                .UpdateNotify()
                .ok()
                .unwrap();
        })
        .join()
        .unwrap();
        assert!(notices.take_dirty());
        unsafe {
            sink.Disconnect().ok().unwrap();
            sink.UpdateNotify().ok().unwrap();
        }
        assert!(!notices.is_dirty());
    }

    /// `DNACALC_DOTNET_SERVER`: the ProgID of a registered RTD server with a `.comhost.dll`, `=`, the text file into which it
    /// writes the place of its .NET, `=`, and a part of the folder that has to be. Set LOCALAPPDATA as for
    /// calc-xll-host's `excel_dna_add_ins_get_their_net`.
    #[cfg(feature = "xll")]
    #[test]
    #[ignore = "needs a registered .NET server and .NET"]
    fn a_net_rtd_server_gets_its_net() {
        let asked = std::env::var("DNACALC_DOTNET_SERVER").expect("a server");
        let [progid, place, folder] = asked.split('=').collect::<Vec<_>>()[..] else { panic!("progid=file=folder") };
        let _ = std::fs::remove_file(place);
        let _apartment = crate::tests::Apartment::new();
        let made = ComServers.create(progid).map(std::mem::forget);
        assert_eq!(made.map_err(|code| format!("{code:#x}")), Ok(()));
        let place = std::fs::read_to_string(place).unwrap();
        println!("{place}");
        assert!(place.contains(folder), "{place}");
        // .NET doesn't leave a process in order.
        use std::io::Write;
        std::io::stdout().flush().unwrap();
        calc_xll_host::end_process(0);
    }
}

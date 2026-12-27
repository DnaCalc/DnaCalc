//! The Rust COM projection: identity/ABI translation plus the COM-owned Office composition.
use crate::{
    application::{ApplicationServices, WorksheetAddins},
    events::Connections,
    office::{AddinMode, Office},
    runtime,
    values::{self, Objects},
};
use calc_object_model::{
    AutoError, AutoValue, Call, Descriptor, EventSource, InvokeKind, ObjectKey, ObjectModel,
    ObjectRef,
    profile::{ApplicationHost, values_only::ValuesOnly},
};
use calc_value::CalcValue;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ptr,
    rc::{Rc, Weak},
    sync::{Arc, atomic::Ordering},
};
use windows::{
    Win32::{Foundation::*, System::Com::*, UI::Accessibility::LresultFromObject},
    core::{IUnknown, Interface},
};

pub(crate) struct State {
    pub apartment: Arc<runtime::Apartment>,
    pub hwnd: usize,
    pub host: Rc<dyn WorksheetAddins>,
    pub model: RefCell<Rc<dyn ObjectModel>>,
    pub office: Office,
    pub connections: Connections,
    pub wrappers: RefCell<HashMap<usize, ObjectRef>>,
    pub application_wrapper: RefCell<Option<IDispatch>>,
    foreign: RefCell<HashMap<u64, Foreign>>,
    next_foreign: Cell<u64>,
    unused: RefCell<Option<Rc<dyn Fn()>>>,
    sheet_controls: RefCell<Option<Rc<crate::sheet_controls::SheetControls>>>,
}
struct Foreign {
    dispatch: IDispatch,
    transfer: bool,
}

/// One lease per object occurrence, including duplicate identities in arrays. A successfully
/// created wrapper owns its occurrence even if a later conversion or QueryInterface fails.
pub(crate) struct ResultValues<'a> {
    state: &'a Rc<State>,
    model: Rc<dyn ObjectModel>,
    values: &'a [AutoValue],
    wrapped: RefCell<Vec<ObjectRef>>,
}
impl Objects for ResultValues<'_> {
    fn wrap(&self, target: &ObjectRef) -> Result<IDispatch, AutoError> {
        let wrapper = self.state.wrap(target)?;
        self.wrapped.borrow_mut().push(target.clone());
        Ok(wrapper)
    }
    fn identify(&self, dispatch: &IDispatch) -> Result<AutoValue, AutoError> {
        self.state.identify(dispatch)
    }
    fn foreign(&self, key: u64) -> Result<IDispatch, AutoError> {
        self.state.foreign(key)
    }
}
impl Drop for ResultValues<'_> {
    fn drop(&mut self) {
        for value in self.values {
            self.state
                .discard_result(value, self.wrapped.get_mut(), &*self.model);
        }
        debug_assert!(self.wrapped.get_mut().is_empty());
    }
}

/// Only keys created by this call (and not explicitly taken by a member) are borrowed.
/// Nested calls have later keys, so their cleanup cannot release an outer call's arguments.
pub(crate) struct ArgumentScope<'a> {
    state: &'a State,
    first: u64,
}
impl Drop for ArgumentScope<'_> {
    fn drop(&mut self) {
        let keys: Vec<_> = self
            .state
            .foreign
            .borrow()
            .iter()
            .filter_map(|(&key, held)| (key >= self.first && !held.transfer).then_some(key))
            .collect();
        for key in keys {
            let held = self.state.foreign.borrow_mut().remove(&key);
            // A client's Release may reenter the projection. Never hold the table borrow.
            drop(held);
        }
    }
}
impl State {
    /// A client let go of an object. When none holds any more, tell the program (see [`Projection::when_unused`]).
    pub fn tell_if_unused(&self) {
        let unused = self.unused.borrow().clone();
        let Some(unused) = unused else { return };
        let only_application = self.wrappers.borrow().len() == 1
            && self.application_wrapper.borrow().as_ref().is_some_and(runtime::only_own_reference);
        if only_application {
            unused();
        }
    }
    pub fn argument_scope(&self) -> ArgumentScope<'_> {
        ArgumentScope {
            state: self,
            first: self.next_foreign.get(),
        }
    }
    fn hold_foreign(&self, dispatch: IDispatch, transfer: bool) -> Result<AutoValue, AutoError> {
        let key = self.next_foreign.get();
        self.next_foreign.set(
            key.checked_add(1)
                .ok_or(AutoError::Status(E_UNEXPECTED.0))?,
        );
        self.foreign
            .borrow_mut()
            .insert(key, Foreign { dispatch, transfer });
        Ok(AutoValue::Foreign(key))
    }
    /// Transfer the client's incoming lease into the COM-owned public-object field.
    pub fn take_foreign(&self, key: u64) -> Result<IDispatch, AutoError> {
        self.apartment.check()?;
        self.foreign
            .borrow_mut()
            .remove(&key)
            .map(|held| held.dispatch)
            .ok_or(AutoError::Disconnected)
    }
    /// A COM-owned result transfers its lease to the outgoing VARIANT, rather than pinning
    /// the provider again in the general foreign-value table after disconnection.
    pub fn foreign_result(&self, dispatch: IDispatch) -> Result<AutoValue, AutoError> {
        self.hold_foreign(dispatch, true)
    }
    pub fn result_values<'a>(self: &'a Rc<Self>, values: &'a [AutoValue]) -> ResultValues<'a> {
        ResultValues {
            state: self,
            model: self.model.borrow().clone(),
            values,
            wrapped: RefCell::default(),
        }
    }
    fn discard_result(
        &self,
        value: &AutoValue,
        wrapped: &mut Vec<ObjectRef>,
        model: &dyn ObjectModel,
    ) {
        match value {
            AutoValue::Object(object) => {
                if let Some(at) = wrapped.iter().position(|target| target == object) {
                    wrapped.swap_remove(at);
                } else {
                    model.released(object);
                }
            }
            AutoValue::Foreign(key) => {
                let transfer = self
                    .foreign
                    .borrow()
                    .get(key)
                    .is_some_and(|held| held.transfer);
                if transfer {
                    let removed = self.foreign.borrow_mut().remove(key);
                    drop(removed);
                }
            }
            AutoValue::Array(array) => {
                for value in &array.values {
                    self.discard_result(value, wrapped, model);
                }
            }
            _ => {}
        }
    }
    pub fn application(&self) -> ObjectRef {
        let model = self.model.borrow().clone();
        model.application()
    }
    pub fn call(
        self: &Rc<Self>,
        target: &ObjectRef,
        call: &Call<'_>,
    ) -> Result<AutoValue, AutoError> {
        self.apartment.check()?;
        let _screen = calc_xll_abi::AddinScreen::program();
        let reply = if self.office.handles(target, call) {
            self.office.invoke(target, call)
        } else {
            let model = self.model.borrow().clone();
            model.invoke(target, call)
        };
        calc_xll_abi::log(|| {
            let short = |value: &dyn std::fmt::Debug| format!("{value:?}").chars().take(160).collect::<String>();
            let args: Vec<_> = call.args.iter().map(|own| short(own)).collect();
            let name = crate::dispatch::type_name(target);
            format!("{name}.{} {:?} ({}) -> {}", call.member.name, call.member.invoke, args.join(", "), short(&reply))
        });
        reply
    }
    pub fn own_members(&self, target: &ObjectRef) -> &'static [calc_object_model::Member] {
        let model = self.model.borrow().clone();
        model.own_members(target)
    }
    pub fn record(&self, error: &AutoError) {
        let model = self.model.borrow().clone();
        model.record_refusal(error);
    }
    pub fn events_enabled(self: &Rc<Self>) -> Result<bool, AutoError> {
        let interface = runtime::id("Application");
        let member = Descriptor::get()
            .member(interface, "EnableEvents", InvokeKind::Get)
            .unwrap();
        let value = self.call(
            &self.application(),
            &Call {
                interface,
                member,
                args: vec![],
                lcid: 0,
            },
        )?;
        let _result = self.result_values(std::slice::from_ref(&value));
        match &value {
            AutoValue::Bool(enabled) => Ok(*enabled),
            _ => values::mismatch(),
        }
    }
}
impl Objects for Rc<State> {
    fn wrap(&self, target: &ObjectRef) -> Result<IDispatch, AutoError> {
        runtime::wrap(self, target)
    }
    fn identify(&self, dispatch: &IDispatch) -> Result<AutoValue, AutoError> {
        self.apartment.check()?;
        if let Some(target) = self
            .wrappers
            .borrow()
            .get(&(dispatch.as_raw() as usize))
            .cloned()
        {
            return Ok(AutoValue::Object(target));
        }
        let held = dispatch.clone();
        self.hold_foreign(held, false)
    }
    fn foreign(&self, key: u64) -> Result<IDispatch, AutoError> {
        self.apartment.check()?;
        let transfer = self
            .foreign
            .borrow()
            .get(&key)
            .is_some_and(|held| held.transfer);
        if transfer {
            return self.take_foreign(key);
        }
        let raw = self
            .foreign
            .borrow()
            .get(&key)
            .map(|held| held.dispatch.as_raw())
            .ok_or(AutoError::Disconnected)?;
        Ok(unsafe { IDispatch::from_raw_borrowed(&raw) }
            .unwrap()
            .clone())
    }
}

/// Lives on the workbook window's STA. Retained COM wrappers disconnect when this is dropped.
pub struct Projection {
    pub(crate) state: Rc<State>,
    services: Rc<ApplicationServices>,
}
impl Projection {
    pub fn new(hwnd: usize, host: Rc<dyn WorksheetAddins>) -> Result<Self, String> {
        let services = Rc::new(ApplicationServices {
            hwnd,
            host: host.clone(),
            events: Cell::new(true),
            sheet: RefCell::new(None),
        });
        let model: Rc<dyn ObjectModel> = Rc::new(ValuesOnly::new(services.clone()));
        let state = Rc::new_cyclic(|weak| State {
            apartment: runtime::Apartment::new(),
            hwnd,
            host,
            model: RefCell::new(model),
            office: Office::new(weak.clone()),
            connections: RefCell::default(),
            wrappers: RefCell::default(),
            application_wrapper: RefCell::default(),
            foreign: RefCell::default(),
            next_foreign: Cell::new(1),
            unused: RefCell::default(),
            sheet_controls: RefCell::default(),
        });
        Ok(Self { state, services })
    }
    /// Call `tell` each time a client in this process lets go of the last object it holds. A server in the client's
    /// process then drops this projection, and with it the application.
    pub fn when_unused(&self, tell: Rc<dyn Fn()>) {
        self.state.unused.replace(Some(tell));
    }
    pub fn application_host(&self) -> Rc<dyn ApplicationHost> {
        self.services.clone()
    }
    pub fn bind_model(&self, model: Rc<dyn ObjectModel>) -> Result<(), String> {
        self.state.apartment.check().map_err(message)?;
        // Binding is done on the STA before add-in activation. Drop a replaced model outside
        // the RefCell borrow so its cleanup can call the projection.
        let old = self.state.model.replace(model);
        drop(old);
        Ok(())
    }
    pub fn event_source(&self) -> &dyn EventSource {
        self
    }
    /// Hands a workbook's events to the add-ins and COM clients, as long as this is there.
    pub fn workbook_events(self: &Rc<Self>) -> Rc<dyn EventSource> {
        Rc::new(Heard(Rc::downgrade(self)))
    }
    pub fn application(&self) -> Result<IDispatch, String> {
        self.state.wrap(&self.state.application()).map_err(message)
    }
    pub fn get_object(&self, wparam: usize, object_id: isize) -> isize {
        if object_id as i32 != -16 || self.state.apartment.check().is_err() {
            return 0;
        }
        let target = ObjectRef::new(runtime::id("Window"), ObjectKey::Window);
        let Ok(window) = self.state.wrap(&target) else {
            return 0;
        };
        unsafe { LresultFromObject(&IDispatch::IID, WPARAM(wparam), &window).0 }
    }
    pub fn verify_layout(&self) -> Result<(), String> {
        self.state.apartment.check().map_err(message)?;
        let application = self.application()?;
        unsafe {
            let mut text = ptr::null();
            let status = runtime::call_version(application.as_raw(), 0, &mut text);
            let text = windows::core::BSTR::from_raw(text);
            status.ok().map_err(|e| e.to_string())?;
            if text.to_string() != "16.0" {
                return Err("COM Version differs from the supplied application model".into());
            }
            let mut value = 0;
            runtime::call_hwnd(application.as_raw(), &mut value)
                .ok()
                .map_err(|e| e.to_string())?;
            if value != self.state.hwnd as i32 {
                return Err("COM Hwnd differs from the application window".into());
            }
        }
        let window = self
            .state
            .wrap(&ObjectRef::new(runtime::id("Window"), ObjectKey::Window))
            .map_err(message)?;
        let mut raw = ptr::null_mut();
        unsafe { window.query(&runtime::guid(runtime::id("Window")), &mut raw) }
            .ok()
            .map_err(|e| e.to_string())?;
        if raw.is_null() {
            return Err("the COM window gives no interface".into());
        }
        drop(unsafe { IUnknown::from_raw(raw) });
        Ok(())
    }
    pub fn enable_events(&self, enabled: bool) -> Result<(), String> {
        let interface = runtime::id("Application");
        let member = Descriptor::get()
            .member(interface, "EnableEvents", InvokeKind::Put)
            .unwrap();
        let value = self
            .state
            .call(
                &self.state.application(),
                &Call {
                    interface,
                    member,
                    args: vec![AutoValue::Bool(enabled)],
                    lcid: 0,
                },
            )
            .map_err(message)?;
        let _result = self.state.result_values(std::slice::from_ref(&value));
        Ok(())
    }
    pub fn after_calculate(&self) -> Result<(), String> {
        self.raise(
            &self.state.application(),
            "AppEvents",
            "AfterCalculate",
            &[],
        )
        .map_err(message)
    }
    /// Compatibility for the command-line workbook harness. The supplied model owns selection.
    pub fn set_sheet(&self, name: &str) -> Result<(), String> {
        // A values-only model answers ActiveSheet from this shell name; a bound workbook model
        // owns its selection and must already answer the same name.
        *self.services.sheet.borrow_mut() = Some(name.to_string());
        let value = self
            .member(&self.state.application(), "ActiveSheet", vec![])
            .map_err(message)?;
        let _result = self.state.result_values(std::slice::from_ref(&value));
        let AutoValue::Object(sheet) = &value else {
            return Err("ActiveSheet returned no worksheet".into());
        };
        let current = self.member(sheet, "Name", vec![]).map_err(message)?;
        let _current = self.state.result_values(std::slice::from_ref(&current));
        if current.as_text().as_deref() == Some(name) {
            Ok(())
        } else {
            Err("the supplied object model owns the active worksheet".into())
        }
    }
    /// Legacy public entry, still forwarded by AddinHost. The bound workbook profile owns
    /// both the worksheet and Range target, just as it does for session observer delivery.
    pub fn sheet_change(&self, row: u32, column: u32) -> Result<(), String> {
        if !(1..=1_048_576).contains(&row) || !(1..=16_384).contains(&column) {
            return Err("SheetChange target is outside the worksheet".into());
        }
        let application = self.state.application();
        let sheet = self
            .member(&application, "ActiveSheet", vec![])
            .map_err(message)?;
        let target = (|| {
            let AutoValue::Object(sheet) = &sheet else {
                return Err(AutoError::excel(1004, "ActiveSheet returned no worksheet"));
            };
            let cells = self.member(sheet, "Cells", vec![])?;
            let _cells = self.state.result_values(std::slice::from_ref(&cells));
            let AutoValue::Object(cells) = &cells else {
                return Err(AutoError::excel(1004, "Worksheet.Cells returned no Range"));
            };
            self.member(
                cells,
                "Item",
                vec![AutoValue::I4(row as i32), AutoValue::I4(column as i32)],
            )
        })();
        match target {
            Ok(target) => self
                .raise(&application, "AppEvents", "SheetChange", &[sheet, target])
                .map_err(message),
            Err(error) => {
                // Before handoff to EventSource, this entry still owns the sheet acquisition.
                let _sheet = self.state.result_values(std::slice::from_ref(&sheet));
                Err(message(error))
            }
        }
    }
    pub(crate) fn member(
        &self,
        target: &ObjectRef,
        name: &str,
        args: Vec<AutoValue>,
    ) -> Result<AutoValue, AutoError> {
        let interface = target.interface;
        let member = Descriptor::get()
            .member(interface, name, InvokeKind::Get)
            .ok_or(AutoError::Status(DISP_E_MEMBERNOTFOUND.0))?;
        self.state.call(
            target,
            &Call {
                interface,
                member,
                args,
                lcid: 0,
            },
        )
    }
    pub fn run_early(&self, name: &str) -> Result<CalcValue, String> {
        let _arguments = self.state.argument_scope();
        let application = self.application()?;
        let name = VARIANT::from(name);
        let missing = values::to_variant(&self.state, &AutoValue::Missing).map_err(message)?;
        let mut output = VARIANT::default();
        unsafe { runtime::call_run(application.as_raw(), &name, &missing, &mut output) }
            .ok()
            .map_err(|e| e.to_string())?;
        values::to_calc(&values::from_variant(&self.state, &output).map_err(message)?)
            .map_err(message)
    }
    /// Admit registered COM add-ins one by one: every one except `except`, or with `others` false only those.
    pub fn admit_com_addins(&self, others: bool, except: Vec<String>) -> Result<(), String> {
        self.state.apartment.check().map_err(message)?;
        self.state.office.admit_addins(others, except).map_err(message)
    }

    /// Set admission for all registered COM add-ins of the application at once.
    pub fn set_registered_com_addins(&self, allowed: bool) -> Result<(), String> {
        self.state.apartment.check().map_err(message)?;
        let mode = if allowed {
            AddinMode::Registered
        } else {
            AddinMode::Disabled
        };
        self.state.office.set_addin_mode(mode).map_err(message)
    }

    /// Connect startup add-ins and deliver startup completion once the workbook is live.
    pub fn start_registered_com_addins(&self) -> Result<Vec<(String, String)>, String> {
        self.state.apartment.check().map_err(message)?;
        self.state
            .office
            .start_registered_addins()
            .map(|failures| {
                failures
                    .into_iter()
                    .map(|(progid, error)| (progid, message(error)))
                    .collect()
            })
            .map_err(message)
    }

    /// The registered COM add-ins, when the application admits them.
    pub fn com_addins(&self) -> Result<Vec<crate::ComAddin>, String> {
        self.state.apartment.check().map_err(message)?;
        self.state.office.listed().map_err(message)
    }

    /// Connect or disconnect a registered COM add-in until the application ends.
    pub fn connect_com_addin(&self, progid: &str, connect: bool) -> Result<(), String> {
        self.state.apartment.check().map_err(message)?;
        self.state.office.connect_listed(progid, connect).map_err(message)
    }

    pub fn close_addins(&self) -> Result<(), String> {
        self.state.apartment.check().map_err(message)?;
        self.state.office.end_pane_windows();
        let controls = self.state.sheet_controls.take();
        if let Some(controls) = controls {
            controls.end_all();
        }
        let xll = self.state.host.close();
        let office = self.state.office.close().map_err(message);
        xll.and(office)
    }
    /// Changes when ribbon providers connect, disconnect or invalidate a control.
    pub fn ribbon_revision(&self) -> u64 {
        self.state.office.ribbon_revision.get()
    }

    /// Who shows the custom task panes of add-ins. Without it an add-in gets no factory for them.
    pub fn set_task_panes(&self, panes: Rc<dyn crate::TaskPanes>) {
        self.state.office.set_task_panes(panes);
    }

    /// Who makes the ActiveX controls that add-ins put on sheets, for the object model. `windows` holds their windows.
    pub fn sheet_controls(&self, windows: Rc<dyn crate::SheetControlWindows>) -> Rc<dyn calc_object_model::sheet_controls::SheetControlHost> {
        let controls = Rc::new(crate::sheet_controls::SheetControls::new(Rc::downgrade(&self.state), windows));
        self.state.sheet_controls.replace(Some(controls.clone()));
        controls
    }

    /// The person changed where the pane `pane` is, and the add-in's handlers hear it.
    pub fn task_pane_moved(&self, pane: u64, change: impl FnOnce(&mut crate::PanePlace)) -> Result<(), String> {
        self.state.apartment.check().map_err(message)?;
        self.state.office.pane_moved(pane, change).map_err(message)
    }

    /// What each connected add-in has on the ribbon and in the context menus now.
    pub fn com_ribbons(&self) -> Result<Vec<crate::ComRibbon>, String> {
        self.state.apartment.check().map_err(message)?;
        self.state.office.com_ribbons().map_err(message)
    }

    /// A person used the control `id` of the ribbon of the add-in `progid`.
    pub fn use_ribbon(&self, progid: &str, id: &str, input: calc_xml::RibbonInput) -> Result<(), String> {
        self.state.apartment.check().map_err(message)?;
        self.state.office.use_ribbon(progid, id, input)
    }

    /// The menu `menu` of the ribbon of the add-in `progid` opens: what it asks for each time is asked for again.
    pub fn ribbon_menu_opens(&self, progid: &str, menu: &str) -> Result<(), String> {
        self.state.apartment.check().map_err(message)?;
        self.state.office.ribbon_menu_opens(progid, menu)
    }

    pub fn ribbons(&self) -> Result<Vec<(String, String)>, String> {
        self.state.apartment.check().map_err(message)?;
        self.state.office.ribbons().map_err(message)
    }
}
impl EventSource for Projection {
    fn raise(
        &self,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        args: &[AutoValue],
    ) -> Result<(), AutoError> {
        self.state.raise(source, interface, event, args)
    }

    fn raise_with_cancel(
        &self,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        args: &[AutoValue],
        cancel: &mut bool,
    ) -> Result<(), AutoError> {
        self.state.raise_event(source, interface, event, args, Some(cancel))
    }
}

/// Hands a workbook's events to the add-ins and COM clients. The thread's runtime keeps its workbooks to the end of
/// the process, and the COM objects have to go before COM does: so a workbook does not keep them.
struct Heard(Weak<Projection>);

impl EventSource for Heard {
    fn raise(&self, source: &ObjectRef, interface: &str, event: &str, args: &[AutoValue]) -> Result<(), AutoError> {
        self.0.upgrade().map_or(Ok(()), |to| to.raise(source, interface, event, args))
    }
    fn raise_with_cancel(
        &self,
        source: &ObjectRef,
        interface: &str,
        event: &str,
        args: &[AutoValue],
        cancel: &mut bool,
    ) -> Result<(), AutoError> {
        self.0.upgrade().map_or(Ok(()), |to| to.raise_with_cancel(source, interface, event, args, cancel))
    }
}

impl Drop for Projection {
    fn drop(&mut self) {
        if let Err(why) = self.close_addins() {
            eprintln!("COM projection shutdown: {why}");
        }
        self.state.apartment.drain();
        self.state
            .apartment
            .connected
            .store(false, Ordering::Release);
        let connections = std::mem::take(&mut *self.state.connections.borrow_mut());
        drop(connections);
        let foreign = std::mem::take(&mut *self.state.foreign.borrow_mut());
        drop(foreign);
        let application = self.state.application_wrapper.take();
        drop(application);
    }
}
pub(crate) fn message(error: AutoError) -> String {
    error.description()
}
use windows::Win32::System::Variant::VARIANT;

#[cfg(test)]
mod legacy_events {
    use super::*;
    use calc_object_model::{ObjectKey, profile::values_only::object};

    struct Model {
        calls: RefCell<Vec<String>>,
        released: RefCell<Vec<ObjectRef>>,
        fail_item: Cell<bool>,
    }
    impl ObjectModel for Model {
        fn application(&self) -> ObjectRef {
            object("Application", ObjectKey::Application)
        }
        fn invoke(&self, _: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError> {
            self.calls.borrow_mut().push(call.label());
            Ok(match call.label().as_str() {
                "_Application.ActiveSheet" => AutoValue::Object(object(
                    "Worksheet",
                    ObjectKey::Worksheet {
                        workbook: 7,
                        sheet: calc_value::SheetId::from_parts(7, 1),
                    },
                )),
                "_Worksheet.Cells" => AutoValue::Object(object(
                    "Range",
                    ObjectKey::Range(calc_func::StoredReference::Tracked { owner: 7, slot: 1 }),
                )),
                "Range.Item" => {
                    assert!(matches!(
                        call.args.as_slice(),
                        [AutoValue::I4(3), AutoValue::I4(4)]
                    ));
                    if self.fail_item.get() {
                        return Err(AutoError::excel(1004, "test Item failure"));
                    }
                    AutoValue::Object(object(
                        "Range",
                        ObjectKey::Range(calc_func::StoredReference::Tracked { owner: 7, slot: 2 }),
                    ))
                }
                "_Application.EnableEvents" => AutoValue::Bool(true),
                _ => return Err(AutoError::not_modelled(call.label(), "dc-1nbp.5")),
            })
        }
        fn released(&self, target: &ObjectRef) {
            self.released.borrow_mut().push(target.clone());
        }
    }
    /// Native-only: verifies public SheetChange forwarding and COM acquisition cleanup.
    #[test]
    fn legacy_sheet_change_uses_the_bound_model_and_releases_each_acquisition() {
        let _apartment = crate::tests::Apartment::new();
        let projection = Projection::new(1, Rc::new(calc_xll_host::XllHost::new(1))).unwrap();
        let model = Rc::new(Model {
            calls: RefCell::default(),
            released: RefCell::default(),
            fail_item: Cell::new(false),
        });
        projection.bind_model(model.clone()).unwrap();
        projection.sheet_change(3, 4).unwrap();
        assert_eq!(
            &model.calls.borrow()[..3],
            &["_Application.ActiveSheet", "_Worksheet.Cells", "Range.Item"]
        );
        let released = model.released.borrow();
        assert_eq!(
            released.len(),
            3,
            "sheet, Cells, target each released once, even without subscribers"
        );
        for slot in [1, 2] {
            assert_eq!(
                released
                    .iter()
                    .filter(|r| r.key
                        == ObjectKey::Range(calc_func::StoredReference::Tracked { owner: 7, slot }))
                    .count(),
                1
            );
        }
        drop(released);
        model.released.borrow_mut().clear();
        model.fail_item.set(true);
        assert!(
            projection
                .sheet_change(3, 4)
                .unwrap_err()
                .contains("test Item failure")
        );
        assert_eq!(
            model.released.borrow().len(),
            2,
            "failed Item releases the sheet and Cells"
        );
    }
}

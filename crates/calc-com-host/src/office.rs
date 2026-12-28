//! COM-owned Office members composed with the supplied object model.
//! State transitions and native leases preserve projection-office.h at ef34ca50.
use crate::{
    addins::{
        DiscoveryError,
        native::{self, Server},
        registered_addins,
    },
    interfaces::{IDTExtensibility2, IRibbonExtensibility},
    projection::State,
    runtime::id,
    values::{self, Objects, status},
};
use calc_object_model::{AutoError, AutoValue, Call, Handlers, InvokeKind, ObjectKey, ObjectRef};
use calc_object_model::command_bars::{CommandBars, NO_WORKBOOK};
use calc_value::ExcelText;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::Path,
    ptr,
    rc::{Rc, Weak},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*, Ole::*, Variant::*},
    },
    core::{BSTR, GUID, HRESULT, IUnknown, Interface, PCWSTR},
};

mod panes;
mod ribbon;
mod vsto;
pub(crate) use panes::keep_owned;
pub use panes::TaskPanes;
pub use ribbon::ComRibbon;

type Result<T> = std::result::Result<T, AutoError>;
fn failure<T>(code: HRESULT) -> Result<T> {
    Err(AutoError::Status(code.0))
}
fn text(value: &str) -> ExcelText {
    ExcelText::from_utf16_code_units(value.encode_utf16().collect())
}
pub(crate) struct ModuleLease(pub HMODULE);
impl Drop for ModuleLease {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}
impl ModuleLease {
    fn retain(path: &Path) -> Result<Self> {
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut module = HMODULE::default();
        unsafe { GetModuleHandleExW(0, PCWSTR(path.as_ptr()), &mut module) }.map_err(status)?;
        Ok(Self(module))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Addins,
    Addin,
    RibbonUi,
    RibbonControl,
    PaneFactory,
    Pane,
}
impl Role {
    fn interface(self) -> &'static str {
        match self {
            Self::Addins => "COMAddIns",
            Self::Addin => "COMAddIn",
            Self::RibbonUi => "IRibbonUI",
            Self::RibbonControl => "IRibbonControl",
            Self::PaneFactory => "ICTPFactory",
            Self::Pane => "_CustomTaskPane",
        }
    }
}
struct Node {
    target: ObjectRef,
    parent: ObjectRef,
    children: RefCell<Vec<u64>>,
    ribbon_id: RefCell<ExcelText>,
    ribbon_tag: RefCell<ExcelText>,
    deleted: Cell<bool>,
    addin: RefCell<Option<Rc<Addin>>>,
    pane: RefCell<Option<Rc<panes::PaneData>>>,
}
struct Addin {
    clsid: GUID,
    progid: String,
    server: Server,
    startup: bool,
    startup_pending: Cell<bool>,
    description: ExcelText,
    extension: RefCell<Option<IDTExtensibility2>>,
    /// The loader of a VSTO add-in, which answers for what other add-ins implement themselves.
    loader: RefCell<Option<windows::core::IUnknown>>,
    public: RefCell<Option<IDispatch>>,
    lease: RefCell<Option<Rc<ModuleLease>>>,
    connected: Cell<bool>,
    transition: Cell<bool>,
    disconnecting: Cell<bool>,
    object_setting: Cell<bool>,
    prepared_generation: Cell<Option<u64>>,
    generation: Cell<u64>,
    failure: Cell<Option<i32>>,
    ui_requested: Cell<bool>,
    xml: RefCell<String>,
    ribbon_initialized: Cell<bool>,
    ribbon: RefCell<Option<Rc<ribbon::Provided>>>,
}
impl Drop for Addin {
    fn drop(&mut self) {
        // Only explicit successful transitions release provider objects or callable code.
        // Failed teardown pins the provider and module until process exit.
        if let Some(object) = self.public.get_mut().take() {
            std::mem::forget(object);
        }
        if let Some(extension) = self.extension.get_mut().take() {
            std::mem::forget(extension);
        }
        if let Some(loader) = self.loader.get_mut().take() {
            std::mem::forget(loader);
        }
        if let Some(lease) = self.lease.get_mut().take() {
            std::mem::forget(lease);
        }
    }
}
struct Transition(Rc<Addin>);
impl Drop for Transition {
    fn drop(&mut self) {
        self.0.transition.set(false);
        self.0.disconnecting.set(false);
    }
}
struct Setting(Rc<Addin>);
impl Drop for Setting {
    fn drop(&mut self) {
        self.0.object_setting.set(false);
        self.0.prepared_generation.set(None);
    }
}
pub(crate) struct CallLease {
    _setting: Option<Setting>,
}

/// Which COM add-ins the current application policy permits.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum AddinMode {
    Disabled,
    Xll,
    Registered,
}

#[derive(Clone, Copy)]
enum Connection {
    AfterStartup,
    Startup,
    UserClosed,
    HostShutdown,
}

impl Connection {
    fn connecting(self) -> bool {
        matches!(self, Self::AfterStartup | Self::Startup)
    }

    fn startup(self) -> bool {
        matches!(self, Self::Startup)
    }

    fn shutdown(self) -> bool {
        matches!(self, Self::HostShutdown)
    }
}

pub(crate) struct Office {
    state: Weak<State>,
    handlers: Handlers<Office>,
    nodes: RefCell<HashMap<u64, Rc<Node>>>,
    next: Cell<u64>,
    addins: Cell<Option<u64>>,
    addin_mode: Cell<AddinMode>,
    /// In [`AddinMode::Registered`]: whether an add-in may connect that nobody decided about, and the programmatic ids
    /// for which the answer is the other one.
    admitted: RefCell<(bool, Vec<String>)>,
    pub ribbon_revision: Cell<u64>,
    bars: CommandBars,
    panes: RefCell<Option<Rc<dyn TaskPanes>>>,
    closing: Cell<bool>,
    failure: Cell<Option<i32>>,
}
impl Office {
    /// Arm native Object assignment before VARIANT marshalling can call a provider's AddRef.
    pub(crate) fn prepare(
        &self,
        target: &ObjectRef,
        member: &calc_object_model::Member,
    ) -> Result<CallLease> {
        if target.interface != id("COMAddIn")
            || member.name != "Object"
            || member.invoke == InvokeKind::Get
        {
            return Ok(CallLease { _setting: None });
        }
        let data = self
            .node(target)?
            .addin
            .borrow()
            .clone()
            .ok_or(AutoError::Disconnected)?;
        if data.object_setting.replace(true) {
            return failure(E_UNEXPECTED);
        }
        data.prepared_generation.set(Some(data.generation.get()));
        Ok(CallLease {
            _setting: Some(Setting(data)),
        })
    }
    pub fn new(state: Weak<State>) -> Self {
        let mut handlers = Handlers::new();
        handlers.on(
            "_Application",
            "COMAddIns",
            InvokeKind::Get,
            Self::application_addins,
        );
        for role in [Role::Addins, Role::Addin] {
            let interface = role.interface();
            handlers.on(interface, "Application", InvokeKind::Get, Self::common_application);
            handlers.on(interface, "Creator", InvokeKind::Get, Self::common_creator);
            handlers.on(interface, "Parent", InvokeKind::Get, Self::common_parent);
        }
        let descriptor = calc_object_model::Descriptor::get();
        for kind in [InvokeKind::Get, InvokeKind::Method] {
            if descriptor.member(id("COMAddIns"), "Item", kind).is_some() {
                handlers.on("COMAddIns", "Item", kind, Self::collection_item);
            }
        }
        handlers.on("COMAddIns", "Count", InvokeKind::Get, Self::collection_count);
        handlers.on(
            "COMAddIns",
            "Update",
            InvokeKind::Method,
            Self::collection_update,
        );
        handlers.on(
            "COMAddIn",
            "Description",
            InvokeKind::Get,
            Self::addin_description,
        );
        handlers.on("COMAddIn", "ProgId", InvokeKind::Get, Self::addin_progid);
        handlers.on("COMAddIn", "Guid", InvokeKind::Get, Self::addin_guid);
        handlers.on(
            "COMAddIn",
            "Connect",
            InvokeKind::Get,
            Self::addin_connected,
        );
        handlers.on("COMAddIn", "Object", InvokeKind::Get, Self::addin_object);
        handlers.on("COMAddIn", "Connect", InvokeKind::Put, Self::addin_connect);
        handlers.on(
            "COMAddIn",
            "Object",
            InvokeKind::Put,
            Self::addin_put_object,
        );
        Self::ribbon_handlers(&mut handlers);
        Self::pane_handlers(&mut handlers);
        Self {
            state,
            handlers,
            nodes: RefCell::default(),
            next: Cell::new(1),
            addins: Cell::new(None),
            addin_mode: Cell::new(AddinMode::Xll),
            admitted: RefCell::new((true, Vec::new())),
            ribbon_revision: Cell::new(0),
            bars: Default::default(),
            panes: RefCell::default(),
            closing: Cell::new(false),
            failure: Cell::new(None),
        }
    }
    fn state(&self) -> Result<Rc<State>> {
        self.state.upgrade().ok_or(AutoError::Disconnected)
    }
    pub fn handles(&self, target: &ObjectRef, call: &Call<'_>) -> bool {
        CommandBars::handles(target, call)
            || matches!(target.key, ObjectKey::Host(_))
            || self.handlers.implements(call.interface, call.member)
    }
    pub fn invoke(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        if CommandBars::handles(target, call) {
            let state = self.state()?;
            let model = state.model.borrow().clone();
            let bars = model.command_bars();
            // Excel's own controls, and macros behind entries, are the program's to answer for.
            let program = call.member.name.ends_with("Mso") || call.member.name == "Execute";
            if program && bars.is_some() {
                return model.invoke(target, call);
            }
            return bars.as_deref().unwrap_or(&self.bars).invoke(
                model.application(),
                target,
                call,
                Some(NO_WORKBOOK),
            );
        }
        // A deleted pane answers in its own way.
        if let ObjectKey::Host(_) = target.key
            && target.interface != id(Role::Pane.interface())
        {
            self.node(target)?;
        }
        self.handlers.dispatch(self, target, call, "dc-snz.2")
    }
    fn node(&self, target: &ObjectRef) -> Result<Rc<Node>> {
        let ObjectKey::Host(key) = target.key else {
            return failure(E_INVALIDARG);
        };
        let node = self
            .nodes
            .borrow()
            .get(&key)
            .cloned()
            .ok_or(AutoError::Disconnected)?;
        if node.deleted.get() {
            return Err(AutoError::Disconnected);
        }
        Ok(node)
    }
    fn make(&self, parent: ObjectRef, role: Role) -> Result<Rc<Node>> {
        let key = self.next.get();
        self.next.set(
            key.checked_add(1)
                .ok_or(AutoError::Status(E_UNEXPECTED.0))?,
        );
        let node = Rc::new(Node {
            target: ObjectRef::new(id(role.interface()), ObjectKey::Host(key)),
            parent,
            children: RefCell::default(),
            ribbon_id: RefCell::new(text("")),
            ribbon_tag: RefCell::new(text("")),
            deleted: Cell::new(false),
            addin: RefCell::default(),
            pane: RefCell::default(),
        });
        self.nodes.borrow_mut().insert(key, node.clone());
        Ok(node)
    }
    fn key(node: &Node) -> u64 {
        let ObjectKey::Host(key) = node.target.key else {
            unreachable!()
        };
        key
    }
    fn children(&self, node: &Node) -> Vec<Rc<Node>> {
        let keys = node.children.borrow().clone();
        let nodes = self.nodes.borrow();
        keys.iter()
            .filter_map(|key| nodes.get(key).filter(|node| !node.deleted.get()).cloned())
            .collect()
    }
    fn addins(&self) -> Result<Rc<Node>> {
        if self.closing.get() {
            return Err(AutoError::Disconnected);
        }
        let key = match self.addins.get() {
            Some(key) => key,
            None => {
                let node = self.make(self.state()?.application(), Role::Addins)?;
                let key = Self::key(&node);
                self.addins.set(Some(key));
                key
            }
        };
        self.nodes
            .borrow()
            .get(&key)
            .cloned()
            .ok_or(AutoError::Disconnected)
    }
    fn application_addins(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);

        let addins = self.addins()?;
        self.refresh(&addins, false)?;
        Ok(AutoValue::Object(addins.target.clone()))
    }
    fn common_creator(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        Ok(AutoValue::I4(0x5843454c))
    }
    fn common_application(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        Ok(AutoValue::Object(self.state()?.application()))
    }
    fn common_parent(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        Ok(AutoValue::Object(self.node(target)?.parent.clone()))
    }
    fn collection_count(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        Ok(AutoValue::I4(
            self.children(self.node(target)?.as_ref()).len() as i32,
        ))
    }
    fn collection_update(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        self.refresh(&self.node(target)?, false)?;
        Ok(AutoValue::Empty)
    }
    fn collection_item(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        let node = self.node(target)?;

        let children = self.children(&node);
        let found = if let Some(key) = call.arg(0).as_text() {
            children.into_iter().find(|child| {
                child
                    .addin
                    .borrow()
                    .as_ref()
                    .is_some_and(|addin| addin.progid.eq_ignore_ascii_case(&key))
            })
        } else {
            let n = values::number(call.arg(0))?;
            if n < 1.0 || n.fract() != 0.0 {
                None
            } else {
                children.get(n as usize - 1).cloned()
            }
        };
        found
            .map(|child| AutoValue::Object(child.target.clone()))
            .ok_or(AutoError::Status(DISP_E_BADINDEX.0))
    }
    fn addin_description(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        let node = self.node(target)?;
        let data = node.addin.borrow().clone().ok_or(AutoError::Disconnected)?;
        Ok(AutoValue::Text(data.description.clone()))
    }
    fn addin_progid(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        let node = self.node(target)?;
        let data = node.addin.borrow().clone().ok_or(AutoError::Disconnected)?;
        Ok(AutoValue::text(&data.progid))
    }
    fn addin_guid(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        let node = self.node(target)?;
        let data = node.addin.borrow().clone().ok_or(AutoError::Disconnected)?;

        let mut buffer = [0u16; 40];
        let n = unsafe { StringFromGUID2(&data.clsid, &mut buffer) };
        if n == 0 {
            return failure(E_UNEXPECTED);
        }
        Ok(AutoValue::Text(ExcelText::from_utf16_code_units(
            buffer[..n as usize - 1].to_vec(),
        )))
    }
    fn addin_connected(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        let node = self.node(target)?;
        let data = node.addin.borrow().clone().ok_or(AutoError::Disconnected)?;
        Ok(AutoValue::Bool(data.connected.get()))
    }
    fn addin_connect(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        let node = self.node(target)?;

        let change = if values::number(call.arg(0))? != 0.0 {
            Connection::AfterStartup
        } else {
            Connection::UserClosed
        };
        self.connect(&node, change)?;
        Ok(AutoValue::Empty)
    }
    fn addin_object(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        let node = self.node(target)?;
        let data = node.addin.borrow().clone().ok_or(AutoError::Disconnected)?;

        let raw = data.public.borrow().as_ref().map(Interface::as_raw);
        match raw {
            Some(raw) => self.state()?.foreign_result(
                unsafe { IDispatch::from_raw_borrowed(&raw) }
                    .unwrap()
                    .clone(),
            ),
            None => Ok(AutoValue::Empty),
        }
    }
    fn addin_put_object(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let _ = (target, call);
        let node = self.node(target)?;
        let data = node.addin.borrow().clone().ok_or(AutoError::Disconnected)?;

        let _setting = if data.prepared_generation.get().is_none() {
            if data.object_setting.replace(true) {
                return failure(E_UNEXPECTED);
            }
            Some(Setting(data.clone()))
        } else {
            None
        };
        let generation = data
            .prepared_generation
            .get()
            .unwrap_or_else(|| data.generation.get());
        let next = match call.arg(0) {
            AutoValue::Empty => None,
            AutoValue::Foreign(key) => Some(self.state()?.take_foreign(*key)?),
            _ => return values::mismatch(),
        };
        if generation != data.generation.get() {
            return failure(E_ABORT);
        }
        if next.is_some()
            && (!data.connected.get() || data.disconnecting.get() || self.closing.get())
        {
            return failure(E_UNEXPECTED);
        }
        if next.is_some()
            && (generation != data.generation.get()
                || !data.connected.get()
                || data.disconnecting.get()
                || self.closing.get())
        {
            return failure(E_ABORT);
        }
        let old = data.public.replace(next);
        drop(old);
        Ok(AutoValue::Empty)
    }

    fn extension(data: &Addin) -> Result<IDTExtensibility2> {
        let raw = data
            .extension
            .borrow()
            .as_ref()
            .map(Interface::as_raw)
            .ok_or(AutoError::Disconnected)?;
        Ok(unsafe { IDTExtensibility2::from_raw_borrowed(&raw) }
            .unwrap()
            .clone())
    }
    /// The VSTO loader of the add-in. Its own `AddRef` runs with nothing of ours borrowed.
    fn loader(data: &Addin) -> Option<IUnknown> {
        let raw = data.loader.borrow().as_ref().map(Interface::as_raw)?;
        unsafe { IUnknown::from_raw_borrowed(&raw) }.cloned()
    }
    /// The interface `I` of a connected add-in.
    fn offered<I: Interface>(data: &Addin) -> Result<windows::core::Result<I>> {
        Ok(match Self::loader(data) {
            Some(loader) => vsto::offered(&loader),
            None => Self::extension(data)?.cast(),
        })
    }
    fn custom(call: impl FnOnce(*mut *mut SAFEARRAY) -> HRESULT) -> Result<()> {
        let mut array = ptr::null_mut();
        let result = call(&mut array);
        drop(values::ArrayOwner(array));
        result.ok().map_err(status)
    }
    fn connect(&self, node: &Rc<Node>, change: Connection) -> Result<()> {
        let connect = change.connecting();
        let shutdown = change.shutdown();
        let data = node.addin.borrow().clone().ok_or(AutoError::Disconnected)?;
        if connect && self.closing.get() {
            return Err(AutoError::Disconnected);
        }
        if connect && self.addin_mode.get() == AddinMode::Disabled {
            return failure(E_ACCESSDENIED);
        }
        if let Some(code) = data.failure.get() {
            return Err(AutoError::Status(code));
        }
        if data.transition.get() {
            return failure(E_UNEXPECTED);
        }
        if data.connected.get() == connect {
            return Ok(());
        }
        data.generation.set(
            data.generation
                .get()
                .checked_add(1)
                .ok_or(AutoError::Status(E_UNEXPECTED.0))?,
        );
        let _screen = calc_xll_abi::AddinScreen::addin();
        data.transition.set(true);
        data.disconnecting.set(!connect);
        let _transition = Transition(data.clone());
        if !connect {
            let extension = Self::extension(&data)?;
            let begin = if shutdown {
                Self::custom(|array| unsafe { extension.OnBeginShutdown(array) })
            } else {
                Ok(())
            };
            let disconnected = Self::custom(|array| unsafe {
                extension.OnDisconnection(if shutdown { 0 } else { 1 }, array)
            });
            if let Err(e) = begin.and(disconnected) {
                data.failure.set(Some(e.number()));
                return Err(e);
            }
            data.connected.set(false);
            data.startup_pending.set(false);
            data.ui_requested.set(false);
            data.xml.borrow_mut().clear();
            self.forget_ribbon(&data);
            self.end_panes_of(node);
            self.mark_ribbon_changed();
            let object = data.public.take();
            let owned = data.extension.take();
            let loader = data.loader.take();
            let lease = data.lease.take();
            drop(object);
            drop(owned);
            drop(loader);
            drop(extension);
            drop(lease);
            return Ok(());
        }
        let state = self.state()?;
        if self.addin_mode.get() == AddinMode::Xll && !Self::is_xll(&state, &data.server) {
            return failure(E_ACCESSDENIED);
        }
        if !self.admits(&state, &data) {
            return failure(E_ACCESSDENIED);
        }
        let application = state.wrap(&state.application())?;
        let item = state.wrap(&node.target)?;
        let make = |context| unsafe { CoCreateInstance::<_, IDTExtensibility2>(&data.clsid, None, context) }.map_err(status);
        // The library is let go last, also when this fails.
        let (lease, loader, extension) = match &data.server {
            Server::InProcess(path) => {
                #[cfg(feature = "xll")]
                calc_xll_host::prepare_com_library(path);
                let extension = make(CLSCTX_INPROC_SERVER)?;
                (Some(Rc::new(ModuleLease::retain(path)?)), None, extension)
            }
            Server::Local => (None, None, make(CLSCTX_LOCAL_SERVER)?),
            Server::Vsto(manifest) => {
                let (extension, loader) = vsto::loader(manifest).map_err(status)?;
                (None, Some(loader), extension)
            }
        };
        // Activation can reenter the STA before the connection is visible.
        if self.closing.get() || self.addin_mode.get() == AddinMode::Disabled {
            return failure(E_ABORT);
        }
        let mut custom = unsafe { SafeArrayCreateVector(VT_VARIANT, 1, 1) };
        let initial = values::ArrayOwner::new(custom)?;
        let startup = VARIANT::from(3i32);
        unsafe { SafeArrayPutElement(custom, &1, (&startup as *const VARIANT).cast()) }
            .map_err(status)?;
        // Publish all live ownership before OnConnection can set COMAddIn.Object or reenter.
        *data.lease.borrow_mut() = lease;
        *data.extension.borrow_mut() = Some(extension);
        *data.loader.borrow_mut() = loader;
        data.connected.set(true);
        let generation = data.generation.get();
        let extension = Self::extension(&data)?;
        let _ = initial.take();
        let connected = unsafe {
            extension.OnConnection(
                application.as_raw(),
                i32::from(change.startup()),
                item.as_raw(),
                &mut custom,
            )
        }
        .ok()
        .map_err(status);
        drop(values::ArrayOwner(custom));
        let result = connected
            .and_then(|_| Self::custom(|array| unsafe { extension.OnAddInsUpdate(array) }))
            .and_then(|_| self.offer_panes(node, &data));
        if let Err(e) = result {
            data.failure.set(Some(e.number()));
            // Microsoft's runtime loaded nothing, for example because it doesn't trust the add-in.
            if let Some(loader) = data.loader.take() {
                data.connected.set(false);
                let extension = data.extension.take();
                drop((extension, loader));
            }
            return Err(e);
        }
        if generation != data.generation.get() || !data.connected.get() {
            return failure(E_ABORT);
        }
        if self.addin_mode.get() == AddinMode::Disabled {
            drop(_transition);
            self.connect(node, Connection::UserClosed)?;
            return failure(E_ABORT);
        }
        data.startup_pending.set(change.startup());
        self.mark_ribbon_changed();
        Ok(())
    }
    fn refresh(&self, collection: &Rc<Node>, at_startup: bool) -> Result<()> {
        if self.closing.get() {
            return Err(AutoError::Disconnected);
        }
        let mode = self.addin_mode.get();
        let state = self.state()?;
        let registrations =
            registered_addins(mode != AddinMode::Disabled).map_err(|error| match error {
                DiscoveryError::Registry(code) => AutoError::Status(code),
                DiscoveryError::WindowsOnly => AutoError::Status(E_NOTIMPL.0),
            })?;
        for registration in registrations {
            let progid = registration.progid.clone();
            if self.children(collection).iter().any(|node| {
                node.addin
                    .borrow()
                    .as_ref()
                    .is_some_and(|a| a.progid.eq_ignore_ascii_case(&progid))
            }) {
                continue;
            }
            let (clsid, server) = match &registration.manifest {
                Some(manifest) => (vsto::LOADER, Server::Vsto(manifest.clone())),
                None => match native::server(&progid) {
                    Some(found) => found,
                    None => continue,
                },
            };
            let is_xll = Self::is_xll(&state, &server);
            if mode == AddinMode::Xll && !is_xll {
                continue;
            }
            let startup = registration.starts_with_application();
            let node = self.make(collection.target.clone(), Role::Addin)?;
            *node.addin.borrow_mut() = Some(Rc::new(Addin {
                clsid,
                progid,
                server,
                startup,
                startup_pending: Cell::new(false),
                description: text(&registration.description),
                extension: RefCell::default(),
                loader: RefCell::default(),
                public: RefCell::default(),
                lease: RefCell::default(),
                connected: Cell::new(false),
                transition: Cell::new(false),
                disconnecting: Cell::new(false),
                object_setting: Cell::new(false),
                prepared_generation: Cell::new(None),
                generation: Cell::new(0),
                failure: Cell::new(None),
                ui_requested: Cell::new(false),
                xml: RefCell::default(),
                ribbon_initialized: Cell::new(false),
                ribbon: RefCell::default(),
            }));
            collection.children.borrow_mut().push(Self::key(&node));
            if is_xll && !at_startup {
                self.connect(&node, Connection::AfterStartup)?;
            }
        }
        Ok(())
    }

    /// The registered add-ins this application may connect, without those a loaded XLL brought: they are its own.
    /// Nothing is connected by listing them.
    pub fn listed(&self) -> Result<Vec<crate::ComAddin>> {
        if self.addin_mode.get() != AddinMode::Registered {
            return Ok(Vec::new());
        }
        let collection = self.addins()?;
        self.refresh(&collection, true)?;
        let state = self.state()?;
        let names = registered_addins(true).unwrap_or_default();
        Ok(self
            .children(&collection)
            .iter()
            .filter_map(|node| {
                let data = node.addin.borrow().clone()?;
                let name = names
                    .iter()
                    .find(|named| named.progid.eq_ignore_ascii_case(&data.progid))
                    .map(|named| named.friendly_name.clone())
                    .unwrap_or_default();
                (!Self::is_xll(&state, &data.server)).then(|| crate::ComAddin {
                    progid: data.progid.clone(),
                    name,
                    connected: data.connected.get(),
                    error: data.failure.get().map(|code| crate::projection::message(AutoError::Status(code))),
                })
            })
            .collect())
    }

    /// Connect or disconnect one of [`Self::listed`] for this run of the application, as a person does in
    /// Excel's COM Add-ins dialog. Its registration stays as it is.
    pub fn connect_listed(&self, progid: &str, connect: bool) -> Result<()> {
        let collection = self.addins()?;
        let node = self.children(&collection).into_iter().find(|node| {
            node.addin.borrow().as_ref().is_some_and(|data| data.progid.eq_ignore_ascii_case(progid))
        });
        let change = if connect { Connection::AfterStartup } else { Connection::UserClosed };
        self.connect(&node.ok_or(AutoError::Status(DISP_E_BADINDEX.0))?, change)
    }

    fn is_xll(state: &State, server: &Server) -> bool {
        matches!(server, Server::InProcess(path) if state.host.is_loaded(path))
    }

    /// Whether the person lets this add-in connect. One that a loaded XLL brought is part of that XLL.
    fn admits(&self, state: &State, data: &Addin) -> bool {
        let (others, except) = &*self.admitted.borrow();
        *others != except.iter().any(|progid| progid.eq_ignore_ascii_case(&data.progid)) || Self::is_xll(state, &data.server)
    }

    /// Let registered add-ins connect: every one except `except`, or with `others` false only those. One that is
    /// connected and no longer admitted is disconnected.
    pub fn admit_addins(&self, others: bool, except: Vec<String>) -> Result<()> {
        let next = (others, except);
        let same = *self.admitted.borrow() == next;
        self.admitted.replace(next);
        if self.addin_mode.replace(AddinMode::Registered) != AddinMode::Registered || !same {
            self.mark_ribbon_changed();
        }
        let Some(key) = self.addins.get() else { return Ok(()) };
        let state = self.state()?;
        let collection = self.nodes.borrow()[&key].clone();
        let mut first = None;
        for node in self.children(&collection) {
            let admitted = node.addin.borrow().as_ref().is_none_or(|data| self.admits(&state, data));
            if !admitted && let Err(error) = self.connect(&node, Connection::UserClosed) {
                first.get_or_insert(error);
            }
        }
        first.map_or(Ok(()), Err)
    }

    pub fn set_addin_mode(&self, mode: AddinMode) -> Result<()> {
        if self.addin_mode.replace(mode) != mode {
            self.mark_ribbon_changed();
        }
        if mode == AddinMode::Disabled
            && let Some(key) = self.addins.get()
        {
            let collection = self.nodes.borrow()[&key].clone();
            let mut first = None;
            for node in self.children(&collection) {
                if let Err(error) = self.connect(&node, Connection::UserClosed) {
                    first.get_or_insert(error);
                }
            }
            if let Some(error) = first {
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn start_registered_addins(&self) -> Result<Vec<(String, AutoError)>> {
        if self.addin_mode.get() != AddinMode::Registered {
            return Ok(Vec::new());
        }
        let collection = self.addins()?;
        self.refresh(&collection, true)?;
        Ok(self.connect_startup(&collection))
    }

    fn connect_startup(&self, collection: &Node) -> Vec<(String, AutoError)> {
        let snapshot = self.children(collection);
        let mut failures = Vec::new();
        let Ok(state) = self.state() else { return failures };
        for node in &snapshot {
            let Some(data) = node.addin.borrow().clone() else {
                continue;
            };
            if data.startup
                && self.admits(&state, &data)
                && let Err(error) = self.connect(node, Connection::Startup)
            {
                failures.push((data.progid.clone(), error));
            }
        }
        // As Excel does: before OnStartupComplete. Whoever fails is asked again when the ribbon is shown, which reports it.
        let _ = self.ribbons();
        for node in &snapshot {
            let Some(data) = node.addin.borrow().clone() else {
                continue;
            };
            if !data.startup_pending.replace(false) {
                continue;
            }
            let _lease = data.lease.borrow().clone();
            let _screen = calc_xll_abi::AddinScreen::addin();
            let result = Self::extension(&data).and_then(|extension| {
                Self::custom(|array| unsafe { extension.OnStartupComplete(array) })
            });
            if let Err(error) = result {
                failures.push((data.progid.clone(), error));
            }
        }
        failures
    }

    pub fn close(&self) -> Result<()> {
        self.closing.set(true);
        if let Some(code) = self.failure.get() {
            return Err(AutoError::Status(code));
        }
        let mut first = None;
        if let Some(key) = self.addins.get() {
            let collection = self.nodes.borrow()[&key].clone();
            for node in self.children(&collection) {
                if let Err(error) = self.connect(&node, Connection::HostShutdown) {
                    first.get_or_insert(error);
                }
            }
        }
        if let Some(error) = first {
            self.failure.set(Some(error.number()));
            return Err(error);
        }
        // Retained controls remain real COM objects but are disconnected from this bounded tree.
        for node in self.nodes.borrow().values() {
            node.deleted.set(true);
        }
        Ok(())
    }
    pub fn ribbons(&self) -> Result<Vec<(String, String)>> {
        if self.closing.get() {
            return Err(AutoError::Disconnected);
        }
        let Some(key) = self.addins.get() else {
            return Ok(Vec::new());
        };
        let collection = self.nodes.borrow()[&key].clone();
        let snapshot = self.children(&collection);
        for node in &snapshot {
            let Some(data) = node.addin.borrow().clone() else {
                continue;
            };
            if !data.connected.get() || data.ui_requested.get() {
                continue;
            }
            let generation = data.generation.get();
            let _lease = data.lease.borrow().clone();
            let _screen = calc_xll_abi::AddinScreen::addin();
            let ribbon = Self::offered::<IRibbonExtensibility>(&data)?;
            if generation != data.generation.get() || !data.connected.get() {
                return failure(E_ABORT);
            }
            let ribbon = match ribbon {
                Ok(ribbon) => ribbon,
                Err(error) if error.code() == E_NOINTERFACE => {
                    data.ui_requested.set(true);
                    continue;
                }
                Err(error) => return Err(status(error)),
            };
            let ribbon_id = BSTR::from("Microsoft.Excel.Workbook");
            let mut xml = ptr::null();
            let result = unsafe { ribbon.GetCustomUI(ribbon_id.as_ptr(), &mut xml) }
                .ok()
                .map_err(status);
            let xml = unsafe { BSTR::from_raw(xml) };
            drop(ribbon);
            if result.is_ok() && (generation != data.generation.get() || !data.connected.get()) {
                return failure(E_ABORT);
            }
            result?;
            *data.xml.borrow_mut() = xml.to_string();
            data.ui_requested.set(true);
        }
        // GetCustomUI may grow the collection; include only connected, completed providers.
        Ok(self
            .children(&collection)
            .iter()
            .filter_map(|node| {
                let data = node.addin.borrow().clone()?;
                if data.connected.get() && data.ui_requested.get() && !data.xml.borrow().is_empty()
                {
                    Some((data.progid.clone(), data.xml.borrow().clone()))
                } else {
                    None
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interfaces::{IDTExtensibility2_Impl, IManagedAddin, IManagedAddin_Impl, IRibbonExtensibility_Impl};
    use std::path::PathBuf;
    use windows::core::{IUnknownImpl, implement};

    #[implement(IDTExtensibility2, IRibbonExtensibility, Agile = false)]
    struct Provider {
        state: Weak<State>,
        node: Rc<Node>,
        mode: i32,
        live: Rc<Cell<u32>>,
        trace: Option<Rc<Trace>>,
    }
    #[derive(Default)]
    struct Trace {
        calls: RefCell<Vec<(&'static str, i32)>>,
        application: Cell<usize>,
        ribbon: RefCell<Option<IDispatch>>,
    }
    impl Drop for Provider {
        fn drop(&mut self) {
            self.live.set(self.live.get() - 1);
        }
    }
    impl IDTExtensibility2_Impl for Provider_Impl {
        unsafe fn OnConnection(
            &self,
            application: *mut std::ffi::c_void,
            mode: i32,
            _: *mut std::ffi::c_void,
            _: *mut *mut SAFEARRAY,
        ) -> HRESULT {
            if let Some(trace) = &self.trace {
                trace.calls.borrow_mut().push(("connection", mode));
                trace.application.set(application as usize);
            }
            if self.mode != 5 {
                return S_OK;
            }
            let state = self.state.upgrade().unwrap();
            let item = state.wrap(&self.node.target).unwrap();
            let provider: IDTExtensibility2 = self.to_interface();
            let provider: IDispatch = provider.cast().unwrap();
            let mut arg = VARIANT::from(provider);
            let mut named = -3;
            let params = DISPPARAMS {
                rgvarg: &mut arg,
                rgdispidNamedArgs: &mut named,
                cArgs: 1,
                cNamedArgs: 1,
            };
            unsafe {
                item.Invoke(
                    7,
                    &GUID::zeroed(),
                    0,
                    DISPATCH_PROPERTYPUT,
                    &params,
                    None,
                    None,
                    None,
                )
            }
            .map_or_else(|e| e.code(), |_| S_OK)
        }
        unsafe fn OnDisconnection(&self, mode: i32, _: *mut *mut SAFEARRAY) -> HRESULT {
            if let Some(trace) = &self.trace {
                trace.calls.borrow_mut().push(("disconnection", mode));
                trace.ribbon.take();
            }
            if self.mode == 4 {
                let state = self.state.upgrade().unwrap();
                let collection = state.office.node(&self.node.parent).unwrap();
                if state.office.refresh(&collection, false) != Err(AutoError::Disconnected) {
                    return E_FAIL;
                }
            }
            if self.mode == 6 { E_FAIL } else { S_OK }
        }
        unsafe fn OnAddInsUpdate(&self, _: *mut *mut SAFEARRAY) -> HRESULT {
            if let Some(trace) = &self.trace {
                trace.calls.borrow_mut().push(("update", 0));
            }
            S_OK
        }
        unsafe fn OnStartupComplete(&self, _: *mut *mut SAFEARRAY) -> HRESULT {
            if let Some(trace) = &self.trace {
                trace.calls.borrow_mut().push(("startup", 0));
            }
            S_OK
        }
        unsafe fn OnBeginShutdown(&self, _: *mut *mut SAFEARRAY) -> HRESULT {
            if let Some(trace) = &self.trace {
                trace.calls.borrow_mut().push(("shutdown", 0));
            }
            S_OK
        }
    }
    impl IRibbonExtensibility_Impl for Provider_Impl {
        unsafe fn GetCustomUI(&self, ribbon_id: *const u16, result: *mut *const u16) -> HRESULT {
            if result.is_null() {
                return E_POINTER;
            }
            unsafe {
                *result = ptr::null();
            }
            if let Some(trace) = &self.trace {
                if unsafe { PCWSTR(ribbon_id).to_string() }.ok().as_deref()
                    != Some("Microsoft.Excel.Workbook")
                {
                    return E_INVALIDARG;
                }
                trace.calls.borrow_mut().push(("customUI", 0));
                unsafe {
                    *result = BSTR::from(r#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui" onLoad="Load"><ribbon><tabs><tab id="t"><group id="g"><button id="run" onAction="Run" getLabel="Label" getEnabled="Enabled" getVisible="Visible"/></group></tab></tabs></ribbon></customUI>"#).into_raw();
                }
                return S_OK;
            }
            let state = self.state.upgrade().unwrap();
            if self.mode == 1 {
                let collection = state.office.node(&self.node.parent).unwrap();
                for _ in 0..32 {
                    let node = state
                        .office
                        .make(collection.target.clone(), Role::Addin)
                        .unwrap();
                    *node.addin.borrow_mut() = Some(Rc::new(data(PathBuf::new())));
                    collection.children.borrow_mut().push(Office::key(&node));
                }
            }
            if self.mode == 2 {
                if let Err(error) = state.office.connect(&self.node, Connection::UserClosed) {
                    return crate::runtime::error(&error, ptr::null_mut());
                }
            }
            unsafe {
                *result = BSTR::from("<customUI/>").into_raw();
            }
            S_OK
        }
    }
    impl IDispatch_Impl for Provider_Impl {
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
            dispid: *mut i32,
        ) -> windows::core::Result<()> {
            if self.trace.is_none() || count != 1 {
                return Err(windows::core::Error::from_hresult(E_NOTIMPL));
            }
            let name = unsafe { (*names).to_string() }?;
            let id = match name.as_str() {
                "Load" => 1,
                "Run" => 2,
                "Label" => 3,
                "Enabled" => 4,
                "Visible" => 5,
                _ => return Err(windows::core::Error::from_hresult(DISP_E_UNKNOWNNAME)),
            };
            unsafe { *dispid = id };
            Ok(())
        }
        fn Invoke(
            &self,
            id: i32,
            _: *const GUID,
            _: u32,
            _: DISPATCH_FLAGS,
            params: *const DISPPARAMS,
            result: *mut VARIANT,
            _: *mut EXCEPINFO,
            _: *mut u32,
        ) -> windows::core::Result<()> {
            let Some(trace) = &self.trace else {
                return Err(windows::core::Error::from_hresult(E_NOTIMPL));
            };
            let params = unsafe { &*params };
            assert_eq!(params.cArgs, 1);
            let argument = IDispatch::try_from(unsafe { &*params.rgvarg })?;
            match id {
                1 => {
                    trace.calls.borrow_mut().push(("onLoad", 0));
                    trace.ribbon.replace(Some(argument));
                }
                2 => {
                    trace.calls.borrow_mut().push(("onAction", 0));
                    let mut control_id = VARIANT::default();
                    unsafe {
                        argument.Invoke(
                            1,
                            &GUID::zeroed(),
                            0,
                            DISPATCH_PROPERTYGET,
                            &DISPPARAMS::default(),
                            Some(&mut control_id),
                            None,
                            None,
                        )
                    }?;
                    assert_eq!(BSTR::try_from(&control_id)?.to_string(), "run");
                }
                3 => {
                    trace.calls.borrow_mut().push(("getLabel", 0));
                    unsafe { *result = VARIANT::from("Run test") };
                }
                4 | 5 => unsafe { *result = VARIANT::from(true) },
                _ => return Err(windows::core::Error::from_hresult(DISP_E_MEMBERNOTFOUND)),
            }
            Ok(())
        }
    }
    fn data(module: std::path::PathBuf) -> Addin {
        Addin {
            clsid: GUID::zeroed(),
            progid: "fixture".into(),
            server: Server::InProcess(module),
            startup: false,
            startup_pending: Cell::new(false),
            description: text(""),
            extension: RefCell::default(),
                loader: RefCell::default(),
            public: RefCell::default(),
            lease: RefCell::default(),
            connected: Cell::new(false),
            transition: Cell::new(false),
            disconnecting: Cell::new(false),
            object_setting: Cell::new(false),
            prepared_generation: Cell::new(None),
            generation: Cell::new(0),
            failure: Cell::new(None),
            ui_requested: Cell::new(false),
            xml: RefCell::default(),
            ribbon_initialized: Cell::new(false),
            ribbon: RefCell::default(),
        }
    }

    /// The buttons that a page shows as usable.
    fn labels(projection: &crate::Projection) -> Vec<String> {
        fn within(element: &calc_xml::RibbonElement, labels: &mut Vec<String>) {
            if ["enabled", "visible"].iter().any(|name| element.attribute(name) == Some("false")) {
                return;
            }
            if element.kind == calc_xml::RibbonKind::Button {
                labels.push(element.attribute("label").unwrap_or_default().into());
            }
            element.children.iter().for_each(|child| within(child, labels));
        }
        let mut labels = Vec::new();
        for shown in projection.com_ribbons().unwrap() {
            assert!(shown.errors.is_empty(), "{:?}", shown.errors);
            within(&shown.ribbon.root, &mut labels);
        }
        labels
    }

    /// Microsoft's VSTO runtime as we know it from its documentation: it loads one add-in, whose ribbon is a service.
    #[implement(IManagedAddin, IServiceProvider, Agile = false)]
    struct Runtime {
        ribbon: IDTExtensibility2,
        trace: Rc<RefCell<Vec<String>>>,
        application: Rc<Cell<usize>>,
    }
    impl IManagedAddin_Impl for Runtime_Impl {
        unsafe fn Load(&self, manifest: *const u16, application: *mut std::ffi::c_void) -> HRESULT {
            let manifest = unsafe { PCWSTR(manifest).to_string() }.unwrap();
            self.trace.borrow_mut().push(format!("load {manifest}"));
            self.application.set(application as usize);
            if manifest == "refused" { E_ACCESSDENIED } else { S_OK }
        }
        unsafe fn Unload(&self) -> HRESULT {
            self.trace.borrow_mut().push("unload".into());
            S_OK
        }
    }
    impl IServiceProvider_Impl for Runtime_Impl {
        fn QueryService(&self, service: *const GUID, iid: *const GUID, object: *mut *mut std::ffi::c_void) -> windows::core::Result<()> {
            // As Microsoft's: only the empty id is known.
            if unsafe { *service } != GUID::zeroed() {
                return Err(E_UNEXPECTED.into());
            }
            unsafe { self.ribbon.query(iid, object) }.ok()
        }
    }

    /// Native-only: a VSTO add-in is loaded by the class that Microsoft documents, and its ribbon works.
    #[test]
    fn a_vsto_add_in_is_loaded_with_its_manifest_and_offers_its_ribbon_as_a_service() {
        let _apartment = crate::tests::Apartment::new();
        let projection = crate::Projection::new(1, Rc::new(calc_xll_host::XllHost::new(1))).unwrap();
        let application = projection.application().unwrap();
        let office = &projection.state.office;
        let collection = office.addins().unwrap();
        let add = |manifest: &str| {
            let node = office.make(collection.target.clone(), Role::Addin).unwrap();
            collection.children.borrow_mut().push(Office::key(&node));
            let mut registration = data(PathBuf::new());
            registration.clsid = vsto::LOADER;
            registration.server = Server::Vsto(manifest.into());
            registration.startup = true;
            node.addin.replace(Some(Rc::new(registration)));
            node
        };
        let node = add("C:\\Sample.vsto|vstolocal");
        let trace = Rc::new(Trace::default());
        let ribbon: IDTExtensibility2 = Provider {
            state: Rc::downgrade(&projection.state),
            node: node.clone(),
            mode: 0,
            live: Rc::new(Cell::new(1)),
            trace: Some(trace.clone()),
        }
        .into();
        let (loads, seen) = (Rc::new(RefCell::default()), Rc::new(Cell::new(0)));
        let runtime: IManagedAddin = Runtime { ribbon, trace: loads.clone(), application: seen.clone() }.into();
        let factory: IClassFactory = FixtureFactory(runtime.cast().unwrap()).into();
        let cookie = unsafe { CoRegisterClassObject(&vsto::LOADER, &factory, CLSCTX_INPROC_SERVER, REGCLS_MULTIPLEUSE) }.unwrap();
        projection.set_registered_com_addins(true).unwrap();
        assert!(office.connect_startup(&collection).is_empty());
        assert_eq!(seen.get(), application.as_raw() as usize);

        assert_eq!(labels(&projection), ["Run test"]);
        projection.use_ribbon("fixture", "run", calc_xml::RibbonInput::Click).unwrap();
        assert!(trace.calls.borrow().contains(&("onAction", 0)));
        // The runtime loads, and the add-in's own class is not called as another add-in is.
        assert!(!trace.calls.borrow().iter().any(|(call, _)| *call == "connection" || *call == "startup"));

        let refused = add("refused");
        assert_eq!(office.connect(&refused, Connection::AfterStartup), Err(AutoError::Status(E_ACCESSDENIED.0)));
        office.connect(&node, Connection::UserClosed).unwrap();
        assert_eq!(*loads.borrow(), ["load C:\\Sample.vsto|vstolocal", "load refused", "unload"]);
        assert!(projection.com_ribbons().unwrap().is_empty());
        unsafe { CoRevokeClassObject(cookie) }.unwrap();
        drop(projection);
    }

    #[implement(IClassFactory, Agile = false)]
    struct FixtureFactory(windows::core::IUnknown);

    impl IClassFactory_Impl for FixtureFactory_Impl {
        fn CreateInstance(
            &self,
            _: windows::core::Ref<'_, windows::core::IUnknown>,
            iid: *const GUID,
            result: *mut *mut std::ffi::c_void,
        ) -> windows::core::Result<()> {
            unsafe { self.0.query(iid, result) }.ok()
        }

        fn LockServer(&self, _: windows::core::BOOL) -> windows::core::Result<()> {
            Ok(())
        }
    }

    /// Native-only: uses COM activation and the descriptor-backed Application and ribbon wrappers.
    #[test]
    fn standalone_provider_uses_startup_ribbon_and_shutdown_lifecycle() {
        let _apartment = crate::tests::Apartment::new();
        let projection =
            crate::Projection::new(1, Rc::new(calc_xll_host::XllHost::new(1))).unwrap();
        let application = projection.application().unwrap();
        let office = &projection.state.office;
        let collection = office.addins().unwrap();
        let node = office.make(collection.target.clone(), Role::Addin).unwrap();
        collection.children.borrow_mut().push(Office::key(&node));
        let trace = Rc::new(Trace::default());
        let live = Rc::new(Cell::new(1));
        let provider: IDTExtensibility2 = Provider {
            state: Rc::downgrade(&projection.state),
            node: node.clone(),
            mode: 0,
            live: live.clone(),
            trace: Some(trace.clone()),
        }
        .into();
        let clsid = unsafe { CoCreateGuid() }.unwrap();
        let factory: IClassFactory = FixtureFactory(provider.into()).into();
        let cookie = unsafe {
            CoRegisterClassObject(&clsid, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)
        }
        .unwrap();
        struct Registered(u32);
        impl Drop for Registered {
            fn drop(&mut self) {
                let _ = unsafe { CoRevokeClassObject(self.0) };
            }
        }
        let registered = Registered(cookie);
        let mut registration = data(PathBuf::new());
        registration.clsid = clsid;
        registration.server = Server::Local;
        registration.startup = true;
        node.addin.replace(Some(Rc::new(registration)));

        projection.set_registered_com_addins(false).unwrap();
        assert_eq!(office.connect_startup(&collection).len(), 1);
        assert!(trace.calls.borrow().is_empty());
        projection.set_registered_com_addins(true).unwrap();
        assert!(office.connect_startup(&collection).is_empty());
        assert_eq!(trace.application.get(), application.as_raw() as usize);
        assert_eq!(
            *trace.calls.borrow(),
            [("connection", 1), ("update", 0), ("customUI", 0), ("startup", 0)]
        );

        assert_eq!(labels(&projection), ["Run test"]);
        projection.use_ribbon("fixture", "run", calc_xml::RibbonInput::Click).unwrap();
        let ui = trace.ribbon.borrow().clone().unwrap();
        let mut arg = VARIANT::from("run");
        let params = DISPPARAMS {
            rgvarg: &mut arg,
            cArgs: 1,
            ..Default::default()
        };
        unsafe {
            ui.Invoke(
                2,
                &GUID::zeroed(),
                0,
                DISPATCH_METHOD,
                &params,
                None,
                None,
                None,
            )
        }
        .unwrap();
        assert_eq!(labels(&projection), ["Run test"]);
        projection.close_addins().unwrap();
        assert!(projection.use_ribbon("fixture", "run", calc_xml::RibbonInput::Click).is_err());
        assert_eq!(
            *trace.calls.borrow(),
            [
                ("connection", 1),
                ("update", 0),
                ("customUI", 0),
                ("startup", 0),
                ("onLoad", 0),
                ("getLabel", 0),
                ("onAction", 0),
                ("getLabel", 0),
                ("shutdown", 0),
                ("disconnection", 0),
            ]
        );
        drop(registered);
        drop(factory);
        assert_eq!(live.get(), 0);
    }

    type Query = unsafe extern "system" fn(
        *mut std::ffi::c_void,
        *const GUID,
        *mut *mut std::ffi::c_void,
    ) -> HRESULT;
    struct QueryHook {
        original: Query,
        state: Weak<State>,
        node: Rc<Node>,
    }
    thread_local! { static QUERY_HOOK: RefCell<Option<QueryHook>> = const { RefCell::new(None) }; }
    unsafe extern "system" fn disconnect_in_query(
        this: *mut std::ffi::c_void,
        iid: *const GUID,
        out: *mut *mut std::ffi::c_void,
    ) -> HRESULT {
        let (original, state, node) = QUERY_HOOK.with(|hook| {
            let hook = hook.borrow();
            let hook = hook.as_ref().unwrap();
            (hook.original, hook.state.clone(), hook.node.clone())
        });
        if !iid.is_null() && unsafe { *iid } == IRibbonExtensibility::IID {
            let state = state.upgrade().unwrap();
            if let Err(error) = state.office.connect(&node, Connection::UserClosed) {
                return crate::runtime::error(&error, ptr::null_mut());
            }
        }
        unsafe { original(this, iid, out) }
    }

    /// Native-only: real IRibbonExtensibility/IDTExtensibility2 callbacks grow, disconnect and set Object reentrantly.
    #[test]
    fn ribbon_callbacks_retain_providers_and_reject_stale_connections() {
        let _apartment = crate::tests::Apartment::new();
        for mode in 1..=5 {
            let projection =
                crate::Projection::new(1, Rc::new(calc_xll_host::XllHost::new(1))).unwrap();
            let office = &projection.state.office;
            let collection = office.addins().unwrap();
            let node = office.make(collection.target.clone(), Role::Addin).unwrap();
            collection.children.borrow_mut().push(Office::key(&node));
            let live = Rc::new(Cell::new(1));
            let provider: IDTExtensibility2 = Provider {
                state: Rc::downgrade(&projection.state),
                node: node.clone(),
                mode,
                live: live.clone(),
                trace: None,
            }
            .into();
            // This controlled provider substitutes only its own QueryInterface slot. The
            // copied windows-rs vtable retains the concrete object's correct identity offsets.
            // Its owned copy outlives every provider reference; production vtables stay static.
            let mut query_table = None;
            if mode == 3 {
                let mut table = Box::new(unsafe { ptr::read(provider.vtable()) });
                QUERY_HOOK.with(|hook| {
                    *hook.borrow_mut() = Some(QueryHook {
                        original: table.base__.base__.QueryInterface,
                        state: Rc::downgrade(&projection.state),
                        node: node.clone(),
                    })
                });
                table.base__.base__.QueryInterface = disconnect_in_query;
                unsafe {
                    (provider.as_raw() as *mut *const crate::interfaces::IDTExtensibility2_Vtbl)
                        .write(&*table);
                }
                query_table = Some(table);
            }
            let data = Rc::new(data(std::env::current_exe().unwrap()));
            data.connected.set(true);
            data.generation.set(1);
            *data.extension.borrow_mut() = Some(provider);
            *node.addin.borrow_mut() = Some(data.clone());
            let result = if mode == 4 {
                office.close().map(|_| Vec::new())
            } else if mode == 5 {
                data.transition.set(true);
                let result = Office::custom(|array| unsafe {
                    Office::extension(&data).unwrap().OnConnection(
                        ptr::null_mut(),
                        0,
                        ptr::null_mut(),
                        array,
                    )
                });
                data.transition.set(false);
                assert!(data.public.borrow().is_some());
                let item = projection.state.wrap(&node.target).unwrap();
                let mut output = VARIANT::default();
                let params = DISPPARAMS::default();
                unsafe {
                    item.Invoke(
                        7,
                        &GUID::zeroed(),
                        0,
                        DISPATCH_PROPERTYGET,
                        &params,
                        Some(&mut output),
                        None,
                        None,
                    )
                }
                .unwrap();
                assert!(IDispatch::try_from(&output).is_ok());
                drop(output);
                result.map(|_| Vec::new())
            } else {
                office.ribbons()
            };
            if mode == 2 || mode == 3 {
                assert_eq!(result.unwrap_err(), AutoError::Status(E_ABORT.0));
                assert!(!data.ui_requested.get());
                assert!(data.xml.borrow().is_empty());
                assert_eq!(live.get(), 0);
            } else {
                result.unwrap();
                if mode == 1 {
                    assert!(data.ui_requested.get());
                    assert_eq!(*data.xml.borrow(), "<customUI/>");
                    assert_eq!(office.children(&collection).len(), 33);
                }
            }
            office.close().unwrap();
            assert_eq!(live.get(), 0);
            if mode == 3 {
                QUERY_HOOK.with(|hook| {
                    hook.take();
                });
            }
            drop(query_table);
        }
    }

    /// Native-only: a failed foreign disconnection is permanent and keeps its provider alive.
    #[test]
    fn failed_disconnection_pins_native_provider_and_repeats_the_failure() {
        let _apartment = crate::tests::Apartment::new();
        let projection =
            crate::Projection::new(1, Rc::new(calc_xll_host::XllHost::new(1))).unwrap();
        let office = &projection.state.office;
        let collection = office.addins().unwrap();
        let node = office.make(collection.target.clone(), Role::Addin).unwrap();
        collection.children.borrow_mut().push(Office::key(&node));
        let live = Rc::new(Cell::new(1));
        let provider: IDTExtensibility2 = Provider {
            state: Rc::downgrade(&projection.state),
            node: node.clone(),
            mode: 6,
            live: live.clone(),
            trace: None,
        }
        .into();
        let data = Rc::new(data(std::env::current_exe().unwrap()));
        data.connected.set(true);
        *data.extension.borrow_mut() = Some(provider);
        *node.addin.borrow_mut() = Some(data.clone());
        assert_eq!(office.close().unwrap_err(), AutoError::Status(E_FAIL.0));
        assert_eq!(office.close().unwrap_err(), AutoError::Status(E_FAIL.0));
        assert_eq!(live.get(), 1);
        assert!(data.connected.get() && data.extension.borrow().is_some());
        // Only the controlled fixture is reclaimed after proving the production failure state.
        let extension = data.extension.take();
        drop(extension);
        data.connected.set(false);
        assert_eq!(live.get(), 0);
    }
}

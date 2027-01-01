use calc_fml::CallableTable as UserFunctions;
use calc_func::{UserFunction, UserFunctionContext};
use calc_value::{CalcValue, SheetId};
use calc_xll_abi::*;
pub(crate) use crate::sys::Module;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};


// Compatibility handling for the exact original PyPI xlOil 0.22.1 loader measured
// in X3 (both wheel profiles contain this file). Its still-loaded core crashes
// during plugin reinitialization after teardown. Do not extrapolate to other
// releases or pretend that a refused reload is a compatibility pass (dc-snz.21).
pub(crate) static XLOIL_0221_REMOVED: AtomicBool = AtomicBool::new(false);
pub(crate) static XLOIL_0221_CLEANED: AtomicBool = AtomicBool::new(false);
pub(crate) static XLOIL_DELAY_RELEASES: AtomicUsize = AtomicUsize::new(0);

/// A path as add-ins are told apart by it.
pub(crate) fn whole(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

#[derive(Clone, Debug)]
pub struct RegistrationInfo {
    pub id: u64,
    pub name: String,
    pub procedure: String,
    pub type_text: String,
    pub signature: XllSignature,
    pub address: usize,
    pub module: PathBuf,
    pub origin: PathBuf,
    pub use_count: u32,
    pub macro_type: i32,
    /// Argument names, category and help text, as `xlfRegister` gave them.
    pub docs: RegistrationDocs,
}
impl RegistrationInfo {
    /// What a person sees of this function: the name, argument names and help `xlfRegister`
    /// gave, with the add-in it came from. An argument the add-in did not name is `arg1`, `arg2`...
    pub fn descriptor(&self) -> calc_fml::CallableDescriptor {
        let file = self.origin.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        let described = self.docs.descriptor(&self.name, format!("xll {file}"), &self.signature);
        // `xlfRegister`'s macro type 0 is a hidden function.
        calc_fml::CallableDescriptor { hidden: self.macro_type == 0, ..described }
    }
}
pub(crate) struct Registration {
    pub info: RegistrationInfo,
    pub module: Rc<Module>,
    pub origin: Rc<Module>,
    pub uses: Cell<u32>,
    pub cif: libffi::middle::Cif,
    /// A thread-safe function that asked xlfRtd on a calculation thread runs on the owner's
    /// thread from then on (dc-8lrg4): Excel serves a connected topic there.
    pub rtd_on_owner: Cell<bool>,
    /// Whether a thread-safe function's calls are short enough to be made here.
    pub short: crate::worker::ShortCalls,
}
pub(crate) struct State {
    pub modules: Vec<Rc<Module>>,
    pub registrations: BTreeMap<u64, Rc<Registration>>,
    pub names: BTreeMap<String, u64>,
    /// What `SET.NAME` gave a value, by folded name.
    pub defined: BTreeMap<String, CalcValue>,
    pub next_id: u64,
    pub sheets: SheetMap,
    pub sheet_names: BTreeMap<SheetId, String>,
    pub active_sheet: Option<SheetId>,
    pub events: BTreeMap<(usize, i32), usize>,
    /// Callback allocations of the whole host, shared by the owner and its calculation workers:
    /// an add-in may keep a callback result past its return and free it in a later entry
    /// (x13: Excel 16.0.20527 serves that on the main thread and on a worker).
    pub allocations: Allocations,
    pub diagnostics: Vec<String>,
    pub hwnd: usize,
    pub thread: u32,
    pub closed: bool,
    pub status: Option<Rc<dyn crate::StatusSink>>,
    pub escape: Option<Rc<crate::EscapeWatch>>,
    pub xl_set: Option<Rc<crate::XlSetHandler>>,
    pub xlc: Option<Rc<crate::XlcHandler>>,
    pub worksheet: Option<Rc<crate::WorksheetHandler>>,
    /// Answers the commands of an add-in that opens or closes, and those that wait for it.
    pub opening: Option<Rc<crate::XlcHandler>>,
    pub early: Vec<(i32, Vec<CalcValue>)>,
    /// Answers `xlDnaObject` for a worksheet function.
    pub function_objects: Option<Rc<crate::FunctionObjectHandler>>,
    /// What VBA runs, for an add-in whose library that VBA calls.
    pub vba: Option<RunningVba>,
    pub workbook: Option<Rc<dyn MacroWorkbook>>,
    /// The workbook that a macro only looks at where `workbook` gives none.
    pub shown: Option<ShownWorkbook>,
    pub workers: Option<Rc<crate::worker::Pool>>,
    pub pending_async: BTreeMap<usize, crate::callbacks::PendingOwner>,
    pub async_continuations: bool,
    pub rtd: Option<Rc<dyn crate::RtdService>>,
    /// The per-call marshalling record, shared with the calculation workers (dc-svxa0).
    pub stage: crate::stage::SharedLog,
    /// The host has no workbook cells to give an add-in (the Formula Explorer's values-only
    /// profile): xlfCaller inside a formula is refused as needing a workbook.
    pub values_only: bool,
    /// This state is a calculation thread's (a thread-safe call on the pool), not the owner's.
    pub calculation_thread: bool,
    /// What the add-ins have on the ribbon, by the add-in's file.
    pub ribbons: BTreeMap<PathBuf, AddinRibbon>,
    /// Counts the changes of `ribbons`.
    pub ribbon_revision: u64,
    /// Counts the functions and commands registered and unregistered.
    pub registered_revision: u64,
    /// On a calculation thread: the call asked xlfRtd, which Excel refuses there (dc-8lrg4).
    pub rtd_refused_on_calculation_thread: bool,
}
/// Gives the workbook in front, or none.
pub type ShownWorkbook = Rc<dyn Fn() -> Option<Rc<dyn MacroWorkbook>>>;

/// The VBA that runs on this thread.
#[derive(Clone)]
pub struct RunningVba {
    /// Lends the call of the formula whose VBA function runs. `false` when no formula calls VBA.
    pub formula: Rc<dyn Fn(&mut dyn FnMut(&mut dyn UserFunctionContext)) -> bool>,
    /// The workbook whose macro runs.
    pub workbook: ShownWorkbook,
}
impl State {
    /// The workbook that the information functions of a macro read.
    pub fn looked_at(&self) -> Option<Rc<dyn MacroWorkbook>> {
        self.workbook.clone().or_else(|| self.shown.as_ref()?())
    }
    pub fn refusal(&mut self, why: impl Into<String>) {
        self.diagnostics.push(why.into());
    }
}
pub(crate) type Shared = Rc<RefCell<State>>;
pub(crate) struct CallbackAllocation {
    pub owner: usize,
    pub _arena: Arena,
    /// The memory of a result that `Excel4` gave out.
    pub _old: crate::old::Operands,
}
// SAFETY: the arena is plain heap storage that native code reaches only through the raw
// pointers handed out with it; the host never dereferences them after publication. Moving the
// owning boxes between threads under the registry's mutex does not move the storage itself.
unsafe impl Send for CallbackAllocation {}
pub(crate) type Allocations = Arc<Mutex<HashMap<usize, CallbackAllocation>>>;

/// Main-thread owned XLL set. Registrations are caller-owned and can be snapshotted into
/// an existing OneCalc/CalcHost session. Each adapter leases its exact module and address.
pub struct XllHost {
    pub(crate) state: Shared,
}
#[derive(Clone, Debug)]
pub struct AsyncReturn {
    pub request: u64,
    pub value: Result<CalcValue, String>,
}
impl XllHost {
    pub fn new(hwnd: usize) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                modules: Vec::new(),
                registrations: BTreeMap::new(),
                names: BTreeMap::new(),
                defined: BTreeMap::new(),
                next_id: 1,
                sheets: SheetMap::default(),
                sheet_names: BTreeMap::new(),
                active_sheet: None,
                events: BTreeMap::new(),
                allocations: Allocations::default(),
                diagnostics: Vec::new(),
                hwnd,
                thread: crate::sys::current_thread_id(),
                closed: false,
                status: None,
                escape: None,
                xl_set: None,
                xlc: None,
                worksheet: None,
                opening: None,
                early: Vec::new(),
                function_objects: None,
                vba: None,
                workbook: None,
                shown: None,
                workers: Some(Rc::new(crate::worker::Pool::new())),
                pending_async: BTreeMap::new(),
                async_continuations: false,
                rtd: None,
                stage: crate::stage::new_log(),
                values_only: false,
                calculation_thread: false,
                rtd_refused_on_calculation_thread: false,
                ribbons: BTreeMap::new(),
                ribbon_revision: 0,
                registered_revision: 0,
            })),
        }
    }
    /// The XLCALL32.DLL module the process has bound, by full path: the executable's own
    /// companion beside it, loaded before the first XLL, or None when there is none.
    pub fn companion_path(&self) -> Option<PathBuf> {
        crate::sys::bind_companion()
    }
    pub fn load(&self, path: &Path) -> Result<(), String> {
        if self.state.borrow().closed {
            return Err("XLL host is closed".into());
        }
        crate::sys::bind_companion();
        let module = Module::load(path)?;
        if self
            .state
            .borrow()
            .modules
            .iter()
            .any(|m| m.handle == module.handle)
        {
            return Err("XLL already loaded by this host".into());
        }
        let open = module.address("xlAutoOpen")?;
        module.bind_host()?;
        module.reserve_runtime_initialization()?;
        // xlAutoOpen runs at an execution boundary. A failed load must restore names and
        // use counts it changed in previously loaded add-ins, as well as remove its own entries.
        let (previous_registrations, previous_names, previous_uses) = {
            let state = self.state.borrow();
            (
                state.registrations.clone(),
                state.names.clone(),
                state
                    .registrations
                    .values()
                    .map(|r| (r.clone(), r.uses.get()))
                    .collect::<Vec<_>>(),
            )
        };
        self.state.borrow_mut().modules.push(module.clone());
        let mut frame = crate::callbacks::Frame::lifecycle(self.state.clone(), module.clone());
        let guard = unsafe { crate::callbacks::enter(&mut frame) };
        // ubs:ignore -- xlAutoOpen has this fixed Excel lifecycle ABI; the export is resolved from the leased module.
        let function: unsafe extern "system" fn() -> i32 = unsafe { std::mem::transmute(open) };
        let result = unsafe { function() };
        drop(guard);
        if result == 0 {
            self.remove_module(&module);
            let mut state = self.state.borrow_mut();
            for (id, registration) in &state.registrations {
                if !previous_registrations.contains_key(id) {
                    registration.uses.set(0);
                }
            }
            state.registrations = previous_registrations;
            state.names = previous_names;
            for (registration, uses) in previous_uses {
                registration.uses.set(uses);
            }
            return Err(format!(
                "xlAutoOpen returned zero: {}. The add-in says only that it could not start. One made with Excel-DNA can \
                 name a version of .NET in its .dna file that is not installed here",
                module.path.display()
            ));
        }
        Ok(())
    }
    /// Publish the document's sheet identity and qualified C API name at a main-lane boundary.
    pub fn set_sheet(&self, sheet: SheetId, qualified_name: String, active: bool) {
        let mut state = self.state.borrow_mut();
        state.sheets.encode(sheet);
        state.sheet_names.insert(sheet, qualified_name);
        if active {
            state.active_sheet = Some(sheet);
        }
    }

    /// A full workbook COM projection uses the current XLL invocation's caller/read view.
    /// OneCalc never attaches that projection. No context or evaluator address is retained.
    pub fn with_workbook_context<T>(
        &self,
        call: impl FnOnce(&mut dyn calc_func::UserFunctionContext) -> Result<T, String>,
    ) -> Result<T, String> {
        crate::callbacks::with_workbook_context(&self.state, call)
    }
    /// `Ok(None)` outside a worksheet invocation (including add-in commands and lifecycle
    /// callbacks); `Err` for an inadmissible frame. The Automation profile may borrow its
    /// command session only for the former. No context address survives the callback.
    pub fn try_with_workbook_context<T>(
        &self,
        call: impl FnOnce(&mut dyn calc_func::UserFunctionContext) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        crate::callbacks::try_with_workbook_context(&self.state, call)
    }
    /// Whether an add-in gave `xlEventRegister` a function.
    pub fn hears_calculations(&self) -> bool {
        !self.state.borrow().events.is_empty()
    }
    /// Call the functions that add-ins gave to `xlEventRegister`: a cancelled calculation tells
    /// them that it was cancelled and then that it ended. Call it between calculations, with
    /// nothing of a workbook borrowed.
    pub fn tell_calculations(&self, cancelled: u64, completed: u64) {
        const ENDED: i32 = 1;
        const CANCELLED: i32 = 2;
        for event in (0..cancelled)
            .flat_map(|_| [CANCELLED, ENDED])
            .chain((0..completed).map(|_| ENDED))
        {
            let told: Vec<_> = {
                let state = self.state.borrow();
                let owners = state.modules.iter();
                owners
                    .filter_map(|module| {
                        let address = state.events.get(&(module.handle as usize, event))?;
                        Some((module.clone(), *address))
                    })
                    .collect()
            };
            for (module, address) in told {
                let mut frame = crate::callbacks::Frame::lifecycle(self.state.clone(), module);
                let guard = unsafe { crate::callbacks::enter(&mut frame) };
                // ubs:ignore -- an event procedure has this fixed ABI (xlcall.h); its module is leased by the frame.
                let tell: unsafe extern "system" fn() -> i32 =
                    unsafe { std::mem::transmute(address) };
                unsafe { tell() };
                drop(guard);
            }
        }
    }
    fn remove_module(&self, module: &Rc<Module>) {
        let mut state = self.state.borrow_mut();
        let ids = state
            .registrations
            .iter()
            // Its own registrations, and those of other add-ins for its exports.
            .filter_map(|(id, r)| {
                (r.origin.handle == module.handle || r.module.handle == module.handle)
                    .then_some(*id)
            })
            .collect::<Vec<_>>();
        // A macro of its that still waits must not run in an add-in loaded later.
        crate::callbacks::take_macro_posts(|name| {
            state
                .names
                .get(&calc_value::fold_workbook_name(name))
                .is_some_and(|id| ids.contains(id))
        });
        for id in ids {
            if let Some(r) = state.registrations.remove(&id) {
                r.uses.set(0);
            }
            state.names.retain(|_, n| *n != id);
        }
        state.modules.retain(|m| m.handle != module.handle);
        if state.ribbons.remove(&whole(&module.path)).is_some() {
            state.ribbon_revision += 1;
        }
        state
            .events
            .retain(|(owner, _), _| *owner != module.handle as usize);
        state
            .allocations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|_, allocation| allocation.owner != module.handle as usize);
    }
    pub fn functions(&self) -> Result<UserFunctions, String> {
        self.functions_with_early_execution(&[])
    }
    /// Whether [`Self::functions`] would register a worksheet function under `name`,
    /// found without building the adapters.
    pub fn registers_function(&self, name: &str) -> bool {
        let state = self.state.borrow();
        let wanted = calc_func::value::fold_workbook_name(name);
        state.names.iter().any(|(registered, id)| {
            state
                .registrations
                .get(id)
                .is_some_and(|r| r.uses.get() != 0 && r.info.macro_type != 2)
                && calc_func::value::fold_workbook_name(registered) == wanted
        })
    }
    /// Stored workbook formulas may use Excel's `_xll.` spelling. Both names bind
    /// the same adapter and registration owner; no provider is loaded a second time.
    pub fn functions_for_workbook(&self) -> Result<UserFunctions, String> {
        let mut functions = self.functions()?;
        let aliases = functions
            .registrations()
            .filter(|(_, name)| !name.to_ascii_lowercase().starts_with("_xll."))
            .map(|(provider, name)| {
                let handle = functions
                    .bind(provider, name)
                    .expect("enumerated native registration");
                (
                    provider.map(str::to_owned),
                    format!("_xll.{name}"),
                    Rc::clone(functions.resolve(handle).expect("live native registration")),
                )
            })
            .collect::<Vec<_>>();
        for (provider, name, function) in aliases {
            functions.register_provider(
                calc_fml::CallableProvider::Xll, provider.as_deref(), &name, function, None,
            )?;
        }
        Ok(functions)
    }
    /// Explicit trusted-owner grants, for example the recorded P08 XPure probe.
    /// `$` alone never grants ordering permission. Republish the resulting callable
    /// table so changed grants receive new callable generations.
    pub fn functions_with_early_execution(
        &self,
        registrations: &[u64],
    ) -> Result<UserFunctions, String> {
        let state = self.state.borrow();
        for id in registrations {
            let r = state
                .registrations
                .get(id)
                .ok_or("unknown early-execution registration")?;
            let signature = &r.info.signature;
            if r.uses.get() == 0
                || r.info.macro_type == 2
                || !signature.thread_safe
                || signature.asynchronous
                || signature.macro_equivalent
                || signature.volatile
            {
                return Err("early execution needs an active nonvolatile synchronous worksheet registration without cached-read privileges (dc-hsa5.4)".into());
            }
        }
        let mut functions = UserFunctions::new();
        for (name, id) in &state.names {
            let Some(registration) = state.registrations.get(id) else {
                continue;
            };
            if registration.uses.get() == 0
                || registration.info.macro_type == 2
                || registration.origin.withdrawn.get()
                || registration.module.withdrawn.get()
            {
                continue;
            }
            let adapter = Rc::new(XllFunction {
                early: registrations.contains(id),
                parallel: if registration.info.signature.thread_safe
                    && !registration.info.signature.asynchronous
                    && !registration.info.signature.volatile
                {
                    state.workers.as_ref().map_or(1, |pool| pool.capacity())
                } else {
                    1
                },
                state: self.state.clone(),
                registration: registration.clone(),
                bound: true,
            });
            // The key is folded; formulas show the name as the add-in spells it.
            let own = &registration.info.name;
            let name = if calc_value::fold_workbook_name(own) == *name { own } else { name };
            functions.register_provider(
                calc_fml::CallableProvider::Xll,
                None,
                name,
                adapter.clone(),
                Some(registration.info.descriptor()),
            )?;
        }
        Ok(functions)
    }
    /// Execute a registered XLL entry on the owning STA. The entry's originating
    /// module supplies its callback context even when a different add-in loaded last.
    pub fn run(&self, name: &str, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        self.run_variant(name, arguments).map(|(value, _)| value)
    }
    /// Preserve the native integer result when projecting Application.Run to VARIANT.
    pub fn run_variant(
        &self,
        name: &str,
        arguments: &[CalcValue],
    ) -> Result<(CalcValue, bool), String> {
        calc_xll_abi::log(|| format!("run {name}"));
        let registration = {
            let state = self.state.borrow();
            let id = state
                .names
                .get(&calc_value::fold_workbook_name(name))
                .ok_or_else(|| {
                    format!(
                        "Cannot run the macro '{name}'. The macro may not be available in this workbook or all macros \
                         may be disabled."
                    )
                })?;
            state
                .registrations
                .get(id)
                .cloned()
                .ok_or("missing command registration")?
        };
        if registration.info.signature.asynchronous {
            return Err(
                "dc-snz.23: asynchronous Application.Run has no admitted continuation".into(),
            );
        }
        XllFunction {
            early: false,
            parallel: 1,
            state: self.state.clone(),
            registration,
            bound: false,
        }
        .invoke_run(arguments)
    }
    /// Run, on this (owning) thread and each in a command frame, the registered macros that add-in
    /// threads posted through the host doorbell since the last call: what Excel does for Excel-DNA's
    /// SyncMacro after a `QueueAsMacro`. Returns how many ran, or the first failure (the rest still run).
    /// A composition calls this between calculations, as Excel runs queued macros when it is idle.
    pub fn run_queued_macros(&self) -> Result<usize, String> {
        self.run_queued_macros_of(|_| true)
    }
    /// [`Self::run_queued_macros`] for the macros whose registrations `which` accepts: one add-in's.
    pub fn run_queued_macros_of(&self, which: impl Fn(&RegistrationInfo) -> bool) -> Result<usize, String> {
        let names = crate::callbacks::take_macro_posts(|name| self.named(name).is_some_and(|info| which(&info)));
        let mut first_error = None;
        for name in &names {
            // Excel-DNA's SyncMacro takes one number, which it ignores.
            let takes_one = self
                .named(name)
                .is_some_and(|info| !info.signature.arguments.is_empty());
            let arguments = [CalcValue::number(0.0)];
            if let Err(why) = self.run(name, if takes_one { &arguments } else { &[] }) {
                first_error.get_or_insert(why);
            }
        }
        match first_error {
            Some(why) => Err(why),
            None => Ok(names.len()),
        }
    }
    /// Whether [`Self::run_queued_macros`] has something to run.
    pub fn has_queued_macros(&self) -> bool {
        self.has_queued_macros_of(|_| true)
    }
    /// Whether [`Self::run_queued_macros_of`] has something to run.
    pub fn has_queued_macros_of(&self, which: impl Fn(&RegistrationInfo) -> bool) -> bool {
        crate::callbacks::has_macro_post(|name| self.named(name).is_some_and(|info| which(&info)))
    }
    /// Whether an add-in registered `name`, in any case.
    pub fn knows(&self, name: &str) -> bool {
        self.named(name).is_some()
    }
    fn named(&self, name: &str) -> Option<RegistrationInfo> {
        let state = self.state.borrow();
        let id = state.names.get(&calc_value::fold_workbook_name(name))?;
        state.registrations.get(id).map(|registration| registration.info.clone())
    }
    pub fn registrations(&self) -> Vec<RegistrationInfo> {
        self.state
            .borrow()
            .registrations
            .values()
            .map(|r| {
                let mut i = r.info.clone();
                i.use_count = r.uses.get();
                i
            })
            .collect()
    }
    /// The currently visible active binding, including re-registration of an older ID.
    /// Inventory order does not determine which registration a worksheet name calls.
    pub fn active_registration_id(&self, name: &str) -> Option<u64> {
        let state = self.state.borrow();
        let id = *state.names.get(&calc_value::fold_workbook_name(name))?;
        state
            .registrations
            .get(&id)
            .filter(|r| r.uses.get() > 0)
            .map(|_| id)
    }
    /// Record the next native calls as they cross the boundary, keeping the `capacity` most recent
    /// (dc-svxa0). Zero turns the record off and drops what it held. Recording changes no call.
    pub fn trace_calls(&self, capacity: usize) {
        crate::stage::set_capacity(&self.state.borrow().stage, capacity);
    }
    /// The calls recorded since the last take, oldest first.
    pub fn take_call_traces(&self) -> Vec<crate::stage::CallTrace> {
        crate::stage::take(&self.state.borrow().stage)
    }
    pub fn diagnostics(&self) -> Vec<String> {
        self.state.borrow().diagnostics.clone()
    }
    /// Read-only qualification for COM classes registered by an already loaded XLL.
    pub fn contains_loaded_module(&self, path: &Path) -> bool {
        if !path.is_absolute() {
            return false;
        }
        let handle = crate::sys::module_handle_by_path(path);
        !handle.is_null()
            && self
                .state
                .borrow()
                .modules
                .iter()
                .any(|m| m.handle == handle)
    }
    /// Sets the sink XLC_MESSAGE writes the status bar through (once).
    /// The values-only profile (the Formula Explorer): an add-in's xlfCaller inside a formula is
    /// refused as needing a workbook, as `ROW()` is there; DNA Calc keeps the default, the full
    /// profile, where it gives the calling cell.
    pub fn set_values_only(&self, values_only: bool) {
        self.state.borrow_mut().values_only = values_only;
    }
    pub fn set_status_sink(&self, sink: Rc<dyn crate::StatusSink>) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        if state.closed || state.status.is_some() {
            return Err("dc-58e8s: status sink already set or host closed".into());
        }
        state.status = Some(sink);
        Ok(())
    }
    /// Sets what answers `xlAbort` for a worksheet function. Without it the answer is FALSE.
    pub fn set_escape_watch(&self, watch: Rc<crate::EscapeWatch>) {
        self.state.borrow_mut().escape = Some(watch);
    }
    /// Connect registered macro xlSet calls to their owning workbook profile. A later call
    /// replaces the handler: the workbook bound last owns the callbacks, as when DNA Calc moves
    /// its object model from the start workbook to Classic's (dc-7e5b6).
    pub fn set_xl_set_handler(&self, handler: Rc<crate::XlSetHandler>) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        if state.closed {
            return Err("dc-17spk.17: xlSet handler set on a closed host".into());
        }
        state.xl_set = Some(handler);
        Ok(())
    }
    /// What answers `xlDnaObject` while a worksheet function runs. It reads the workbook through
    /// [`Self::try_with_workbook_context`].
    pub fn set_function_object_handler(&self, handler: Rc<crate::FunctionObjectHandler>) {
        self.state.borrow_mut().function_objects = Some(handler);
    }
    /// Give what VBA runs, for an add-in's library that VBA calls with a `Declare`: the C API answers there as in a command
    /// or in a worksheet function. The host that was given it last serves the VBA of this thread.
    pub fn set_running_vba(&self, running: RunningVba) {
        self.state.borrow_mut().vba = Some(running);
        crate::callbacks::serve_macros(&self.state);
    }
    /// What answers Excel's commands (`xlc...`) that an add-in calls while it opens or closes, such as `xlcOnKey`. Those
    /// that came before are given to it now.
    pub fn set_opening_handler(&self, handler: Rc<crate::XlcHandler>) {
        let early = {
            let mut state = self.state.borrow_mut();
            state.opening = Some(handler.clone());
            std::mem::take(&mut state.early)
        };
        for (command, operands) in early {
            if let Err((_, why)) = handler(command, &operands) {
                self.state.borrow_mut().refusal(why);
            }
        }
    }
    /// Connect registered macro command callbacks to their owning workbook; a later call
    /// replaces the handler, as [`Self::set_xl_set_handler`] does.
    pub fn set_xlc_handler(&self, handler: Rc<crate::XlcHandler>) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        if state.closed {
            return Err("dc-17spk.17: xlc handler set on a closed host".into());
        }
        state.xlc = Some(handler);
        Ok(())
    }
    /// Connect the worksheet functions that registered macros call to their owning workbook, as
    /// [`Self::set_xlc_handler`] does for commands. Without one they see values only, and no clock.
    pub fn set_worksheet_handler(&self, handler: Rc<crate::WorksheetHandler>) {
        self.state.borrow_mut().worksheet = Some(handler);
    }
    /// The workbook registered macros work on while they run, or none. It takes their `xlSet` too, before
    /// [`Self::set_xl_set_handler`]'s handler. Returns the one before.
    pub fn set_macro_workbook(&self, workbook: Option<Rc<dyn MacroWorkbook>>) -> Option<Rc<dyn MacroWorkbook>> {
        std::mem::replace(&mut self.state.borrow_mut().workbook, workbook)
    }
    /// Give the workbook that macros look at (`GET.DOCUMENT`, `SELECTION`, `xlCoerce`) where [`Self::set_macro_workbook`]
    /// gave none.
    pub fn set_shown_workbook(&self, shown: ShownWorkbook) {
        self.state.borrow_mut().shown = Some(shown);
    }
    /// What the add-in at `path` has on the ribbon.
    pub fn ribbon(&self, path: &Path) -> Vec<RibbonText> {
        self.state.borrow().ribbons.get(&whole(path)).map(AddinRibbon::texts).unwrap_or_default()
    }
    /// Keep what the person did on the ribbon of the add-in at `path`, for the command that hears of it.
    pub fn tell_ribbon(&self, path: &Path, event: String) {
        self.state.borrow_mut().ribbons.entry(whole(path)).or_default().tell(event);
    }
    /// Counts what the add-ins have registered and unregistered.
    pub fn registered_revision(&self) -> u64 {
        self.state.borrow().registered_revision
    }
    /// Counts the changes of what the add-ins have on the ribbon.
    pub fn ribbon_revision(&self) -> u64 {
        self.state.borrow().ribbon_revision
    }
    pub fn live_callback_allocations(&self) -> usize {
        self.state.borrow().allocations.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len()
    }
    pub fn runtime_delay_releases(&self) -> usize {
        XLOIL_DELAY_RELEASES.load(Ordering::Acquire)
    }
    /// Includes canceled tasks until native code acknowledges physical return.
    pub fn outstanding_native_calls(&self) -> usize {
        self.reap_cancelled_async();
        self.state.borrow().pending_async.len()
    }
    /// The RTD servers the loaded add-ins serve through their `DnaCalcRtd*` exports
    /// ([`crate::rtd`]): the server source of an [`crate::RtdClient`] off Windows.
    pub fn rtd_servers(&self) -> Box<dyn crate::RtdServerSource> {
        Box::new(crate::rtd::XllServers { state: Rc::downgrade(&self.state) })
    }
    pub fn set_rtd_service(&self, service: Rc<dyn crate::RtdService>) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        if state.closed || state.rtd.is_some() {
            return Err("dc-snz.23: RTD service already set or host closed".into());
        }
        state.rtd = Some(service);
        Ok(())
    }
    /// Return messages only. The composition must resolve each request to its complete
    /// owner-issued P07 token and call HostSession::complete_async before resuming.
    pub fn take_async_returns(&self) -> Vec<AsyncReturn> {
        self.take_async_returns_of(|_| true)
    }
    /// [`Self::take_async_returns`] of the requests that `wanted` names. The others stay to be taken.
    pub fn take_async_returns_of(&self, wanted: impl Fn(u64) -> bool) -> Vec<AsyncReturn> {
        self.reap_cancelled_async();
        self.state
            .borrow()
            .pending_async
            .iter()
            .filter_map(|(&request, held)| {
                if !held.completion.active.load(Ordering::Acquire) || !wanted(request as u64) {
                    return None;
                }
                let value = held.completion.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()?;
                (!held.completion.forwarded.swap(true, Ordering::AcqRel)).then_some(AsyncReturn {
                    request: request as u64,
                    value: value.map(calc_xll_values::normalize_return),
                })
            })
            .collect()
    }
    fn reap_cancelled_async(&self) {
        let keys = self
            .state
            .borrow()
            .pending_async
            .iter()
            .filter_map(|(&key, held)| {
                (!held.completion.active.load(Ordering::Acquire)
                    && held.completion.is_settled())
                .then_some(key)
            })
            .collect::<Vec<_>>();
        for key in keys {
            crate::callbacks::cancel(key);
            self.state.borrow_mut().pending_async.remove(&key);
        }
    }
    /// Select the owner-driven async route before publishing callable adapters.
    /// OneCalc's explicit single-formula controller keeps the synchronous wait route.
    pub fn set_async_continuations(&self, enabled: bool) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        if !state.pending_async.is_empty() {
            return Err("native async calls are still pending".into());
        }
        state.async_continuations = enabled;
        Ok(())
    }
    pub fn close(&self) -> Result<(), String> {
        if self.state.borrow().closed {
            return Ok(());
        }
        self.reap_cancelled_async();
        if !self.state.borrow().pending_async.is_empty() {
            return Err("dc-snz.23: XLL removal waits for outstanding native async handles".into());
        }
        let service = self.state.borrow().rtd.clone();
        if let Some(service) = service {
            service.close()?;
        }
        let modules = self.state.borrow().modules.clone();
        let mut failures = Vec::new();
        for module in modules.iter().rev() {
            // The program ends: threads that an add-in or its libraries started may still run their code (Python's
            // numeric libraries keep some), so the module stays loaded.
            module.async_issued.set(true);
            if let Err(why) = self.unload_module(module, false) {
                failures.push(why);
            }
        }
        self.state.borrow_mut().closed = true;
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join(", "))
        }
    }
    /// Remove one add-in at an execution boundary. Outstanding registry snapshots are
    /// invalidated before their module leases can be released; the host can then reload it.
    pub fn unload(&self, path: &Path) -> Result<(), String> {
        let module = self.find_module(path)?;
        self.unload_module(&module, false)
    }
    /// Remove one add-in the way the Add-in Manager does (dc-xiqbe.1): `xlAutoRemove`, then
    /// `xlAutoClose`, then the module goes. `unload` and `close` keep the UNREGISTER route.
    pub fn remove(&self, path: &Path) -> Result<(), String> {
        let module = self.find_module(path)?;
        self.unload_module(&module, true)
    }
    /// Leave the functions of the XLL at `path` out of the tables [`Self::functions`] gives from now on, or put
    /// them back. An owner withdraws them before it removes the XLL: the cells that call them recalculate without
    /// them, and what those calls held (asynchronous handles, RTD topics) ends.
    pub fn withdraw(&self, path: &Path, withdrawn: bool) -> Result<(), String> {
        self.find_module(path)?.withdrawn.set(withdrawn);
        Ok(())
    }
    /// Whether the XLL at `path` cannot be removed yet: an RTD server runs, or a call of its own waits for its
    /// asynchronous result. Once it is withdrawn, asking also ends what its earlier calls declared.
    pub fn in_use(&self, path: &Path) -> Result<bool, String> {
        self.reap_cancelled_async();
        let module = self.find_module(path)?;
        if module.withdrawn.get() {
            let service = self.state.borrow().rtd.clone();
            if let Some(service) = service {
                service.end_calls(&module.rtd_providers.borrow())?;
            }
        }
        Ok(self.removal_waits(&module).is_some())
    }
    /// What the removal of `module` waits for.
    fn removal_waits(&self, module: &Rc<Module>) -> Option<&'static str> {
        let service = self.state.borrow().rtd.clone();
        if service.is_some_and(|service| service.has_live_servers(module.handle as usize)) {
            return Some("dc-snz.23: XLL removal waits for RTD server termination");
        }
        let waits = self.state.borrow().pending_async.values().any(|pending| {
            pending.registration.origin.handle == module.handle
                || pending.registration.module.handle == module.handle
        });
        waits.then_some("dc-snz.23: XLL removal waits for outstanding native async handles")
    }
    fn find_module(&self, path: &Path) -> Result<Rc<Module>, String> {
        let target = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        self.state
            .borrow()
            .modules
            .iter()
            .find(|m| std::fs::canonicalize(&m.path).ok().as_ref() == Some(&target))
            .cloned()
            .ok_or_else(|| "XLL is not loaded".to_owned())
    }
    fn unload_module(&self, module: &Rc<Module>, manager_removal: bool) -> Result<(), String> {
        self.reap_cancelled_async();
        if let Some(why) = self.removal_waits(module) {
            return Err(why.into());
        }
        if module.measured_xloil {
            // Retain this process-lifetime fact even if teardown only partly succeeds.
            XLOIL_0221_REMOVED.store(true, Ordering::Release);
        }
        let mut failures = Vec::new();
        if manager_removal && let Ok(address) = module.address("xlAutoRemove") {
            let mut frame = crate::callbacks::Frame::lifecycle(self.state.clone(), module.clone());
            let guard = unsafe { crate::callbacks::enter(&mut frame) };
            // ubs:ignore -- xlAutoRemove uses this fixed lifecycle ABI and a resolved, leased-module export.
            let remove: unsafe extern "system" fn() -> i32 = unsafe { std::mem::transmute(address) };
            if unsafe { remove() } as i16 == 0 {
                failures.push(format!("xlAutoRemove returned zero: {}", module.path.display()));
            }
            drop(guard);
        }
        // Unload and close are Excel's UNREGISTER route: the X2 AOT, net48 and net8 traces, the X3
        // xlw/xlOil traces and the X4/X5 traces (crates/calc-xll-reference/traces) show Excel
        // entering only xlAutoClose there. xlAutoRemove is the Add-in Manager's removal action
        // (answer 13, A.3 #12) and belongs to the manager-removal route, `remove`.
        if let Ok(address) = module.address("xlAutoClose") {
            let mut frame = crate::callbacks::Frame::lifecycle(self.state.clone(), module.clone());
            let guard = unsafe { crate::callbacks::enter(&mut frame) };
            // ubs:ignore -- xlAutoClose uses this fixed lifecycle ABI and a resolved, leased-module export.
            let close: unsafe extern "system" fn() -> i32 = unsafe { std::mem::transmute(address) };
            if unsafe { close() } as i16 == 0 {
                failures.push(format!(
                    "xlAutoClose returned zero: {}",
                    module.path.display()
                ));
            }
            drop(guard);
        }
        if failures.is_empty() {
            module.delay_cleanup.set(true);
        }
        self.remove_module(module);
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join(", "))
        }
    }
}
impl Drop for XllHost {
    fn drop(&mut self) {
        if self.state.try_borrow_mut().is_err() {
            // A panic ends a call that uses the state. What the state holds stays loaded.
            std::mem::forget(self.state.clone());
            return;
        }
        if let Err(e) = self.close() {
            self.state.borrow_mut().refusal(e);
            // A parked invocation can outlive its host handle. Keep native code
            // loaded until process exit when its owner did not drain/cancel it.
            let state = self.state.borrow();
            std::mem::forget(state.modules.clone());
            if !state.pending_async.is_empty() {
                // Final teardown cannot join a hung native task or a task
                // waiting for a callback owner that is being dropped.
                std::mem::forget(state.workers.clone());
            }
            for pending in state.pending_async.values() {
                std::mem::forget(pending.registration.clone());
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct XllFunction {
    pub early: bool,
    pub parallel: usize,
    pub state: Shared,
    pub registration: Rc<Registration>,
    pub bound: bool,
}
impl fmt::Debug for XllFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("XllFunction")
            .field("registration", &self.registration.info)
            .finish()
    }
}
pub(crate) fn refuse_native_error(context: &mut dyn UserFunctionContext, why: &str) {
    for (prefix, owner) in [
        ("dc-snz.2:", "dc-snz.2"),
        ("dc-snz.23:", "dc-snz.23"),
    ] {
        if why.starts_with(prefix) {
            context.refuse_by("an XLL invocation capability is not modelled", owner);
            break;
        }
    }
}
impl UserFunction for XllFunction {
    fn register_id(&self) -> Option<u64> {
        Some(self.registration.info.id)
    }
    fn permits_early_execution(&self) -> bool {
        self.early
    }
    fn max_parallel_calls(&self) -> usize {
        self.parallel
    }
    /// Excel leaves the other cells calculating while a `>..X` function waits (docs/research/async-mechanisms-excel.md).
    fn allows_concurrent_async(&self) -> bool {
        let signature = &self.registration.info.signature;
        signature.asynchronous && !signature.thread_safe
    }
    /// A `#` function that gets a reference is volatile, as Excel treats it.
    fn always_beyond_arguments(&self) -> Option<calc_func::BeyondArguments> {
        let signature = &self.registration.info.signature;
        let reference = |kind: &XllType| kind.allows_reference();
        if signature.asynchronous {
            Some(calc_func::BeyondArguments::Later)
        } else if signature.volatile || signature.macro_equivalent && signature.arguments.iter().any(reference) {
            Some(calc_func::BeyondArguments::Volatile)
        } else {
            None
        }
    }
    fn state_lane(&self) -> Option<u64> {
        (!self.registration.info.signature.thread_safe)
            .then_some(self.registration.origin.handle as u64)
    }
    /// A function on the main thread may call another of its add-in, or itself, as with `xlUDF`.
    fn permits_reentry(&self) -> bool {
        let signature = &self.registration.info.signature;
        !signature.asynchronous && !signature.thread_safe
    }
    fn begin_call(
        &self,
        arguments: &[CalcValue],
        frame: calc_func::UserInvocationFrame,
        context: &mut dyn UserFunctionContext,
    ) -> Result<Option<Box<dyn calc_func::UserFunctionInvocation>>, String> {
        if frame.owner_only() && !self.registration.info.signature.asynchronous {
            return Ok(None);
        }
        if !self.state.borrow().async_continuations {
            return Ok(None);
        }
        if self.registration.info.signature.thread_safe
            && !self.registration.info.signature.asynchronous
            && !self.registration.rtd_on_owner.get()
        {
            // The window of an exploratory call is there while the function runs, so it runs on this thread.
            if self.short_calls_here() || context.purpose().is_exploratory() {
                return Ok(None);
            }
            let pool =
                self.state.borrow().workers.clone().ok_or_else(|| {
                    context.refuse_by("native calculation pool stopped", "dc-snz.23")
                })?;
            let _reading = reading_with(context.environment());
            let arguments = crate::worker::read_arguments(self, arguments, context)?;
            let call = crate::worker::submit(self, &pool, &arguments, context.caller(), true)
                .map_err(|why| {
                    refuse_native_error(context, &why);
                    why
                })?;
            return Ok(Some(Box::new(call)));
        }
        if !self.registration.info.signature.asynchronous {
            return Ok(None);
        }
        if self.registration.info.signature.thread_safe {
            return Err(context.refuse_by(
                "thread-safe native async entry is not modelled",
                "dc-snz.23",
            ));
        }
        Ok(Some(Box::new(NativeAsyncInvocation {
            function: self.clone(),
            arguments: arguments.to_vec(),
            pending: None,
            finished: false,
        })))
    }
    fn cached_reads(&self) -> bool {
        self.registration.info.signature.macro_equivalent
    }
    /// Ordinary and `$` worksheet registrations get status 64 for a reference whose producer is
    /// not calculated yet, and are entered again after it (P03, x17). A `#` registration reads
    /// the cached value instead; async registrations wait for D.7.
    fn reevaluation_policy(&self) -> Option<calc_func::UserReevaluationReason> {
        let info = &self.registration.info;
        (!info.signature.macro_equivalent && !info.signature.asynchronous && info.macro_type != 2)
            .then_some(calc_func::UserReevaluationReason::XllUncalcedUnwind)
    }
    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        self.invoke(arguments, None)
    }
    fn call_with_context(
        &self,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        let wizard = context.purpose().is_exploratory().then(crate::sys::Wizard::open);
        let result = self.invoke(arguments, Some(&mut *context));
        drop(wizard);
        if let Err(why) = &result {
            refuse_native_error(context, why);
        }
        result
    }
}

struct NativeAsyncInvocation {
    function: XllFunction,
    arguments: Vec<CalcValue>,
    pending: Option<crate::callbacks::Pending>,
    finished: bool,
}
impl fmt::Debug for NativeAsyncInvocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeAsyncInvocation")
            .field("request", &self.pending.as_ref().map(|p| p.key))
            .field("finished", &self.finished)
            .finish()
    }
}
impl calc_func::UserFunctionInvocation for NativeAsyncInvocation {
    fn resume(
        &mut self,
        context: &mut dyn UserFunctionContext,
        _quantum: u64,
    ) -> Result<calc_func::UserFunctionStep, String> {
        use calc_func::UserFunctionStep;
        if self.finished {
            return Err("native async activation already completed".into());
        }
        if let Some(pending) = &self.pending {
            let request = pending.key as u64;
            if let Some(value) = context.take_async_result(request) {
                self.pending.take();
                self.finished = true;
                return Ok(UserFunctionStep::Complete(value));
            }
            return Ok(UserFunctionStep::Awaiting { request });
        }
        match self
            .function
            .start_inline(&self.arguments, Some(&mut *context), false)
            .map_err(|why| {
                refuse_native_error(context, &why);
                why
            })? {
            crate::invoke::NativeReturn::Value(value, _) => {
                self.finished = true;
                Ok(UserFunctionStep::Complete(value))
            }
            crate::invoke::NativeReturn::Pending(pending) => {
                let request = pending.key as u64;
                self.pending = Some(pending);
                Ok(UserFunctionStep::Awaiting { request })
            }
        }
    }
}

pub(crate) fn current_sheet(context: &Option<&mut dyn UserFunctionContext>) -> Option<SheetId> {
    context.as_ref().and_then(|c| c.caller()).map(|c| c.sheet())
}


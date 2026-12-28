//! VBA adapter outside calc-func and calc-fml. A loaded module retains one project session.
//! A load that names no backend uses the JIT where [`default_backend`] has one, and the interpreter
//! (VM3) elsewhere. A project under the debugger always runs on VM3.

use calc_fml::CallableTable as UserFunctions;
use calc_func::value::{ArrayShape, CalcArray, CalcValue, CoreRef, ExcelText, WorksheetErrorCode};
use calc_func::value::{CellKey, ReferenceLike, fold_workbook_name};
use calc_func::{UserFunction, UserFunctionContext};
pub use calcvba_host::{Backend, JitDecline};
/// The way from a page's event into VBA that lets a macro on the JIT wait for the page.
#[cfg(all(feature = "browser-jit", target_arch = "wasm32"))]
pub use calcvba_host::wasm_code::coroutine::enter as enter_from_page;
#[cfg(all(feature = "browser-jit", target_arch = "wasm32"))]
pub use runtime::set_forms_code_source;
pub mod calcforms;
mod context;
pub mod data_object;
pub mod region;
pub mod debug;
mod descriptor;
pub mod dialog;
mod msforms_constants;
pub mod events;
pub mod files;
pub mod forms;
#[cfg(target_os = "wasi")]
#[path = "../forms_writer.rs"]
pub mod forms_writer;
mod invocation_model;
pub mod office;
pub mod policy;
pub mod portability;
mod projection;
mod recordset;
pub mod run_values;
mod runtime;
pub mod shared_projects;
pub mod stand_in;
pub mod typelib_table;
mod virtual_fs;
pub use dialog::{
    DialogAnswer, DialogAnswers, DialogCall, DialogHelp, DialogQuestion, DialogReply, InputBoxHandler, MsgBoxHandler,
};
pub use office::{
    OfficeModule, OfficeModuleKind, OfficeProject, OfficeReadLimits, OfficeReference,
    read_office_project, read_office_project_for_execution, read_office_project_with,
};
pub use context::{JitReport, LoadContext};
use runtime::{CodeCache, Module, OwnedSession, Range, SpreadsheetContext, Value};
use std::{cell::RefCell, collections::BTreeSet, fmt, mem::ManuallyDrop, rc::Rc};

thread_local! {
    static CODE_CACHE: RefCell<ThreadCode> = RefCell::new(ThreadCode(ManuallyDrop::new(CodeCache::new(16,8*1024*1024))));
}

/// The compiled code of a thread. When it goes, it waits for the thread that still optimizes a large procedure of it.
/// Windows ends a thread under a lock that every other thread needs to begin or to end, so waiting there would stop the
/// whole program for ever: there the code of a thread that ends stays in memory, at most the cache's size.
/// [`clear_code_cache`] frees it before.
struct ThreadCode(ManuallyDrop<CodeCache>);

impl Drop for ThreadCode {
    fn drop(&mut self) {
        if !cfg!(windows) {
            // SAFETY: dropped once, here, and not used after.
            unsafe { ManuallyDrop::drop(&mut self.0) }
        }
    }
}

/// Whether the program itself adds the procedure `name` of `module` to a project. A person gets no list with it, and nothing
/// runs it unasked.
pub fn is_added(module: &str, name: &str) -> bool {
    name.starts_with(shared_projects::ENTRY)
        || [stand_in::MODULE, calcforms::LIFETIME_MODULE, shared_projects::RECORDS].contains(&module)
}

/// The engine of a load that names none: the JIT on x86-64 (dc-irxz8) and on a Mac with an Apple processor, and in a
/// browser where a macro on it can wait for the page: the browser has JSPI and the load came through `enter_from_page`.
/// CalcVBA's JIT is not tested on other processors, so those keep the interpreter.
fn default_backend() -> Backend {
    #[cfg(all(feature = "browser-jit", target_arch = "wasm32"))]
    if calcvba_host::wasm_code::coroutine::available() {
        return Backend::Jit;
    }
    if cfg!(any(target_arch = "x86_64", all(target_os = "macos", target_arch = "aarch64"))) { Backend::Jit } else { Backend::Interpreter }
}

/// Process-local diagnostics for the current thread's bounded immutable-code cache.
pub fn code_cache_stats() -> calcvba_host::CacheStats {
    CODE_CACHE.with(|cache| cache.borrow().0.stats())
}
/// Release cached code owners. Live registrations retain code and project state safely.
pub fn clear_code_cache() {
    CODE_CACHE.with(|cache| cache.borrow_mut().0.clear());
}
/// Borrow the active worksheet-function invocation context, if any. Workbook hosts use this
/// inside [`calc_object_model::ObjectModel`] to route UDF `Caller`, `Range.Value2`,
/// `WorksheetFunction` and `Volatile` through the engine's live invocation.
pub fn with_active_invocation<R>(
    call: impl FnOnce(&mut dyn UserFunctionContext) -> R,
) -> Option<R> {
    let mut call = Some(call);
    let mut result = None;
    runtime::spreadsheet::with_user_context(&mut |ctx| {
        if let Some(f) = call.take() {
            result = Some(f(ctx));
        }
    });
    result
}
fn prepare_module(
    module: Module,
    backend: Backend,
    model: Option<Rc<dyn calc_object_model::ObjectModel>>,
    values_only: bool,
) -> Result<OwnedSession, runtime::Error> {
    CODE_CACHE.with(|cache| {
        cache
            .try_borrow_mut()
            .map_err(|_| {
                runtime::Error::Backend("code cache is already preparing a module".into())
            })?
            .0
            .prepare(module, backend, model, values_only)
    })
}

/// What a host does with worksheet functions that need a workbook. OneCalc hosts functions only:
/// a `ValuesOnly` host registers a function with an `As Range` (object) parameter as a typed
/// refusal. DNA Calc hosts workbooks and takes `Full` (dc-svqh).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Full,
    ValuesOnly,
}

/// The reason a values-only host gives for what needs a workbook.
pub const NEEDS_A_WORKBOOK: &str = "needs a workbook: open in DNA Calc";

/// The capabilities a standard module can request, predicted from its bound OxIR (the module is
/// compiled, never run). Compare with the audit log of a run under `policy`.
pub fn predict_module(name: &str, source: &str) -> Result<policy::Prediction, String> {
    let _scope =
        calcvba_com::ComPolicyScope::enter(|_, _| Err("native COM disabled for triage".into()));
    let module = Module::load_spreadsheet(&LoadContext::default(), name, source).map_err(|e| e.to_string())?;
    Ok(module.predicted_capabilities())
}

pub const DEFAULT_STEP_BUDGET: u64 = 150_000;
pub const EXAMPLE_MODULE: &str =
    "Public Function Add2(a As Double, b As Double) As Double\n    Add2 = a + b\nEnd Function\n";

/// Compile a module and construct replacement registrations before the host publishes them.
/// Both bare and module-qualified public Function names are registered; Subs remain private
/// to VBA. Single rectangular references remain live Range objects during each host call.
pub fn load_module(name: &str, source: &str, max_steps: u64) -> Result<UserFunctions, String> {
    load_module_in(&LoadContext::default(), name, source, max_steps, None, Profile::Full)
}

/// [`load_module`] for a host with a [`Profile`]: under `ValuesOnly`, functions with `As Range`
/// parameters register as typed refusals and the others load.
pub fn load_module_with_profile(
    name: &str,
    source: &str,
    max_steps: u64,
    profile: Profile,
) -> Result<UserFunctions, String> {
    load_module_in(&LoadContext::default(), name, source, max_steps, None, profile)
}

/// Select an exact backend for parity tests and hosts that require one. An explicit JIT
/// decline is returned to the caller; execution never switches backend after it starts.
pub fn load_module_with_backend(
    name: &str,
    source: &str,
    max_steps: u64,
    backend: Backend,
) -> Result<UserFunctions, String> {
    load_module_in(&LoadContext::default(), name, source, max_steps, Some(backend), Profile::Full)
}

/// [`load_module`] with the files and policy of `context`, the backend (`None` selects one) and the profile.
pub fn load_module_in(
    context: &LoadContext,
    name: &str,
    source: &str,
    max_steps: u64,
    backend: Option<Backend>,
    profile: Profile,
) -> Result<UserFunctions, String> {
    let module = Module::load_spreadsheet(context, name, source).map_err(|e| e.to_string())?;
    Ok(prepare_project(
        module,
        max_steps,
        backend.unwrap_or_else(default_backend),
        profile,
        None,
    )
    .map_err(|failed| failed.why)?
    .functions)
}

/// Why a compiled module did not become a project.
struct NotPrepared {
    why: String,
    /// The backend cannot compile some code of the module, which the interpreter runs.
    beyond_backend: bool,
}
impl From<String> for NotPrepared {
    fn from(why: String) -> Self {
        Self { why, beyond_backend: false }
    }
}

fn prepare_project(
    module: Module,
    max_steps: u64,
    backend: Backend,
    profile: Profile,
    model: Option<Rc<dyn calc_object_model::ObjectModel>>,
) -> Result<events::LoadedProject, NotPrepared> {
    let metadata = module.functions().cloned().collect::<Vec<_>>();
    let mut refusals = module
        .worksheet_refusals()
        .map(|(name, qualified, reason)| (name.to_owned(), qualified.to_owned(), reason))
        .collect::<Vec<_>>();
    // A standard module can have a procedure with the same name as one in another module.
    // Those procedures keep their qualified entries. The bare worksheet name needs its
    // own refusal until Excel's handling of that name has been measured.
    let mut names = BTreeSet::new();
    let mut ambiguous = BTreeSet::new();
    for name in metadata.iter().map(|f| f.name.as_str())
        .chain(refusals.iter().map(|(name, _, _)| name.as_str()))
    {
        let folded = fold_workbook_name(name);
        if !names.insert(folded.clone()) {
            ambiguous.insert(folded);
        }
    }
    // A values-only host registers a function that takes a reference (an `As Range` parameter)
    // as a refusal: it needs a workbook to read the reference from. The other functions keep
    // their index in the module.
    let needs_workbook = |f: &runtime::Function| {
        profile == Profile::ValuesOnly && f.parameters.iter().any(|p| p.type_name == "Object")
    };
    refusals.extend(
        metadata
            .iter()
            .filter(|f| needs_workbook(f))
            .map(|f| (f.name.clone(), f.qualified_name.clone(), NEEDS_A_WORKBOOK)),
    );
    let values_only = profile == Profile::ValuesOnly;
    let session = prepare_module(module, backend, model, values_only).map_err(|e| NotPrepared {
        why: e.to_string(),
        beyond_backend: matches!(e, runtime::Error::UnsupportedBackend(_)),
    })?;
    let session = Rc::new(session);
    let sheets = Rc::new(RefCell::new(Sheets { values_only: profile == Profile::ValuesOnly, ..Sheets::default() }));
    let mut functions = UserFunctions::new();
    for (index, metadata) in metadata.into_iter().enumerate() {
        if needs_workbook(&metadata) || is_added(&metadata.module, &metadata.name) {
            continue;
        }
        // A Variant parameter receives a reference argument as a Range, unread (measured for
        // ByVal and ByRef Variant; typed, object and ParamArray parameters are not measured).
        let unread_references = metadata
            .parameters
            .iter()
            .map(|parameter| parameter.type_name == "Variant" && !parameter.param_array)
            .collect();
        let function = Rc::new(VbaFunction {
            session: session.clone(),
            sheets: sheets.clone(),
            name: metadata.qualified_name.clone(),
            index,
            max_steps,
            unread_references,
        });
        let descriptor = calc_fml::CallableDescriptor {
            name: metadata.name.clone(),
            origin: format!("VBA module {}", metadata.module),
            category: metadata
                .category_number
                .map_or_else(String::new, |id| id.to_string()),
            description: metadata.description,
            parameters: metadata
                .parameters
                .into_iter()
                .map(|parameter| calc_fml::CallableParameter {
                    name: parameter.name,
                    description: String::new(),
                    optional: parameter.optional,
                    repeats: parameter.param_array,
                })
                .collect(),
            ..Default::default()
        };
        let qualified = calc_fml::CallableDescriptor {
            name: metadata.qualified_name.clone(),
            ..descriptor.clone()
        };
        if !ambiguous.contains(&fold_workbook_name(&metadata.name)) {
            functions.register_provider(
                calc_fml::CallableProvider::Vba, None, &metadata.name, function.clone(), Some(descriptor),
            )?;
        }
        functions.register_provider(
            calc_fml::CallableProvider::Vba, None, &metadata.qualified_name, function, Some(qualified),
        )?;
    }
    for (name, qualified, reason) in refusals {
        let function = Rc::new(RefusedVbaFunction {
            session: session.clone(),
            name: qualified.clone(),
            reason,
        });
        if !ambiguous.contains(&fold_workbook_name(&name)) {
            functions.register_provider(
                calc_fml::CallableProvider::Vba, None, &name, function.clone(), None,
            )?;
        }
        functions.register_provider(
            calc_fml::CallableProvider::Vba, None, &qualified, function, None,
        )?;
    }
    for name in ambiguous {
        let function = Rc::new(RefusedVbaFunction {
            session: session.clone(),
            name: name.clone(),
            reason: "worksheet call with multiple VBA functions of the same name",
        });
        functions.register_provider(calc_fml::CallableProvider::Vba, None, &name, function, None)?;
    }
    Ok(events::LoadedProject { session, functions, hidden_lines: Default::default() })
}

struct RefusedVbaFunction {
    session: Rc<OwnedSession>,
    name: String,
    reason: &'static str,
}
impl fmt::Debug for RefusedVbaFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RefusedVbaFunction")
            .field("name", &self.name)
            .field("reason", &self.reason)
            .finish()
    }
}
impl RefusedVbaFunction {
    fn package(&self) -> &'static str {
        if self.reason == NEEDS_A_WORKBOOK {
            "dc-0f1k"
        } else {
            "dc-snz"
        }
    }
}
impl UserFunction for RefusedVbaFunction {
    fn state_lane(&self) -> Option<u64> {
        Some(Rc::as_ptr(&self.session) as usize as u64)
    }
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        Err(format!(
            "{}: {} ({})",
            self.name,
            self.reason,
            self.package()
        ))
    }
    fn call_with_context(
        &self,
        _: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        // A plain Err would become calculated #VALUE! and could be hidden by
        // IFERROR. The existing context refusal retains the owning work package.
        Err(context.refuse_by(self.reason, self.package()))
    }
}

struct VbaFunction {
    session: Rc<OwnedSession>,
    sheets: Rc<RefCell<Sheets>>,
    name: String,
    index: usize,
    max_steps: u64,
    unread_references: Vec<bool>,
}

impl fmt::Debug for VbaFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VbaFunction")
            .field("name", &self.name)
            .field("max_steps", &self.max_steps)
            .field("backend", &self.session.backend())
            .finish()
    }
}

struct VbaActivation {
    activation: Box<dyn calcvba_host_api::Invocation>,
    session: Rc<OwnedSession>,
    sheets: Rc<RefCell<Sheets>>,
}
impl fmt::Debug for VbaActivation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VbaActivation")
            .field("id", &self.activation.frame().id)
            .finish_non_exhaustive()
    }
}
impl calc_func::UserFunctionInvocation for VbaActivation {
    fn resume(
        &mut self,
        context: &mut dyn UserFunctionContext,
        quantum: u64,
    ) -> Result<calc_func::UserFunctionStep, String> {
        let bridge = ContextBridge {
            context: RefCell::new(context),
            sheets: self.sheets.clone(),
        };
        self.session
            .in_context(&bridge, || {
                self.activation
                    .resume(quantum)
                    .map_err(runtime::adapter_error)
            })
            .map_err(|e| bridge.execution_error(e))
            .and_then(|progress| match progress {
                calcvba_host_api::InvocationProgress::Suspended => {
                    Ok(calc_func::UserFunctionStep::Suspended)
                }
                calcvba_host_api::InvocationProgress::Returned(value) => {
                    let value = match value {
                        calcvba_host_api::OwnedValue::Long(n) => CalcValue::number(f64::from(n)),
                        calcvba_host_api::OwnedValue::Double(n) if n.is_finite() => {
                            CalcValue::number(n)
                        }
                        _ => return Err("unsupported typed VBA result".into()),
                    };
                    Ok(calc_func::UserFunctionStep::Complete(value))
                }
            })
    }
}
impl UserFunction for VbaFunction {
    fn state_lane(&self) -> Option<u64> {
        Some(Rc::as_ptr(&self.session) as usize as u64)
    }
    fn reevaluation_policy(&self) -> Option<calc_func::UserReevaluationReason> {
        Some(calc_func::UserReevaluationReason::ProvisionalArguments)
    }
    fn cached_reads(&self) -> bool {
        true
    }
    fn unread_reference_parameters(&self) -> &[bool] {
        &self.unread_references
    }
    fn begin_call(
        &self,
        arguments: &[CalcValue],
        frame: calc_func::UserInvocationFrame,
        context: &mut dyn UserFunctionContext,
    ) -> Result<Option<Box<dyn calc_func::UserFunctionInvocation>>, String> {
        // A macro-owned calculation is synchronous and borrows its active budget.
        // It cannot create an owning activation with a different context pointer.
        if events::callback_active() {
            return Ok(None);
        }
        let bridge = ContextBridge {
            context: RefCell::new(context),
            sheets: self.sheets.clone(),
        };
        let arguments = arguments
            .iter()
            .map(|value| bridge.argument(value))
            .collect::<Result<Vec<_>, _>>()?;
        let frame = calcvba_host_api::InvocationFrame::new(frame.id, frame.parent, frame.read_view);
        self.session
            .in_context(&bridge, || {
                self.session
                    .begin_typed(self.index, &arguments, frame, self.max_steps)
            })
            .map_err(|e| bridge.execution_error(e))
            .map(|activation| {
                activation.map(|activation| {
                    Box::new(VbaActivation {
                        activation,
                        session: self.session.clone(),
                        sheets: self.sheets.clone(),
                    }) as Box<dyn calc_func::UserFunctionInvocation>
                })
            })
    }

    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        let args = arguments
            .iter()
            .map(to_vba)
            .collect::<Result<Vec<_>, _>>()?;
        from_vba(
            self.session
                .call(self.index, &args, self.max_steps)
                .map_err(|e| e.to_string())?,
        )
    }
    fn call_with_context(
        &self,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        let mut bridge = ContextBridge {
            context: RefCell::new(context),
            sheets: self.sheets.clone(),
        };
        let arguments = arguments
            .iter()
            .map(|value| bridge.argument(value))
            .collect::<Result<Vec<_>, _>>()?;
        // A macro holds its session for the whole call. Even a function with a
        // typed entry must reenter that run to see its globals and spend its steps.
        // Another project's typed function uses the callback context below.
        if events::callback_active() {
            if let Some(result) = self.session.call_on_active_run(self.index, &arguments, &mut bridge) {
                return from_vba(result.map_err(|e| bridge.execution_error(e))?);
            }
            if self.session.dynamic(self.index).is_some() {
                return Err(bridge.context.get_mut().refuse_by(
                    "a worksheet function outside the owning typed route, called inside a document event",
                    "dc-hsa5.12",
                ));
            }
        }
        from_vba(
            self.session
                .call_with_context(self.index, &arguments, self.max_steps, &mut bridge)
                .map_err(|e| bridge.execution_error(e))?,
        )
    }
}

fn to_vba(value: &CalcValue) -> Result<Value, String> {
    if value.callable_value().is_some() {
        return Err("a VBA argument cannot be a LAMBDA".into());
    }
    Ok(match value.core_ref() {
        CoreRef::Empty => Value::Empty,
        CoreRef::Missing => Value::Missing,
        CoreRef::Number(n) if n.is_finite() => Value::Number(n),
        CoreRef::Logical(b) => Value::Boolean(b),
        CoreRef::Text(t) => Value::Text(
            String::from_utf16(t.utf16_code_units()).map_err(|_| "invalid UTF-16 argument")?,
        ),
        CoreRef::Error(e) => {
            Value::Error(error_number(e).ok_or("unsupported worksheet error argument")?)
        }
        CoreRef::Array(a) => {
            let shape = a.shape();
            let mut cells = Vec::with_capacity(a.cell_count());
            for row in 0..shape.rows {
                for col in 0..shape.cols {
                    let cell = a.get(row, col).expect("inside array");
                    if cell.as_array().is_some() {
                        return Err("nested VBA arrays are not supported".into());
                    }
                    cells.push(to_vba(cell)?);
                }
            }
            Value::Array {
                rows: u32::try_from(shape.rows).map_err(|_| "array too tall")?,
                columns: u32::try_from(shape.cols).map_err(|_| "array too wide")?,
                cells,
            }
        }
        _ => {
            return Err("unsupported VBA argument (missing, reference or nonfinite number)".into());
        }
    })
}

fn from_vba(value: Value) -> Result<CalcValue, String> {
    Ok(match value {
        Value::Empty => CalcValue::empty(),
        Value::Missing => return Err("a VBA function returned a missing argument".into()),
        Value::Range(_) => {
            return Err("a VBA Range result was not materialized by the spreadsheet host".into());
        }
        Value::Number(n) if n.is_finite() => CalcValue::number(n),
        Value::Number(_) => return Err("nonfinite VBA result".into()),
        Value::Boolean(b) => CalcValue::logical(b),
        Value::Text(t) => {
            if t.encode_utf16().count() > 32767 {
                return Err("VBA result exceeds the cell text limit".into());
            }
            CalcValue::text(ExcelText::from_utf16_code_units(t.encode_utf16().collect()))
        }
        Value::Error(n) => CalcValue::error(
            WorksheetErrorCode::all()
                .into_iter()
                .find(|e| error_number(*e) == Some(n))
                .ok_or_else(|| format!("unknown VBA worksheet error {n}"))?,
        ),
        Value::Array {
            rows,
            columns,
            cells,
        } => {
            let cells = cells
                .into_iter()
                .map(from_vba)
                .collect::<Result<Vec<_>, _>>()?;
            CalcValue::array(
                CalcArray::new(
                    ArrayShape {
                        rows: rows as usize,
                        cols: columns as usize,
                    },
                    cells,
                )
                .ok_or("malformed VBA array result")?,
            )
        }
    })
}

// Same Automation error numbers as calc-oracle-excel's value conversion. Busy has no admitted
// Automation code in that contract and is refused rather than assigned an invented number.
fn error_number(error: WorksheetErrorCode) -> Option<i32> {
    use WorksheetErrorCode::*;
    Some(match error {
        Null => 2000,
        Div0 => 2007,
        Value => 2015,
        Ref => 2023,
        Name => 2029,
        Num => 2036,
        NA => 2042,
        GettingData => 2043,
        Spill => 2045,
        Connect => 2046,
        Blocked => 2047,
        Field => 2049,
        Calc => 2050,
        Busy => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn typed_activations_resume_once_and_keep_old_code_and_state_across_replacement() {
        struct Context;
        impl UserFunctionContext for Context {
            fn caller(&self) -> Option<CellKey> {
                None
            }
            fn refuse(&mut self, reason: &'static str) -> String {
                reason.into()
            }
            fn values_of(&mut self, _: &ReferenceLike) -> Result<CalcValue, String> {
                Err("unexpected read".into())
            }
            fn worksheet_function(
                &mut self,
                _: &str,
                _: &[CalcValue],
            ) -> Result<CalcValue, String> {
                Err("unexpected callback".into())
            }
        }
        let source = "Private entries As Long\nPublic Function Counted(ByVal count As Long) As Double\n Dim total As Double\n entries=entries+1\n Do While count > 0\n total=total+1#\n count=count-1\n Loop\n Counted=total+entries\nEnd Function\nPublic Function EntryCount() As Long\n EntryCount=entries\nEnd Function\n";
        let mut backends = vec![Backend::Interpreter];
        #[cfg(not(target_arch = "wasm32"))]
        backends.push(Backend::Jit);
        for backend in backends {
            // Exceeds CalcVBA's MAX_TYPED_SLOTS (1024) so owning_typed declines and
            // begin_call falls back to call_with_context.
            let locals = (0..1030)
                .map(|n| format!(" Dim slot{n} As Long\n"))
                .collect::<String>();
            let wide = format!(
                "Public Function Scalar() As Double\n{locals} Scalar=42#\nEnd Function\n"
            );
            let fallback = load_module_with_backend("Wide", &wide, 10_000, backend).unwrap();
            let function = fallback
                .resolve(fallback.bind(None, "Scalar").unwrap())
                .unwrap();
            assert!(
                function
                    .begin_call(
                        &[],
                        calc_func::UserInvocationFrame::new(None, Rc::new(())),
                        &mut Context
                    )
                    .unwrap()
                    .is_none(),
                "pure layout is insufficient for an owning activation"
            );
            assert_eq!(
                function.call_with_context(&[], &mut Context).unwrap(),
                CalcValue::number(42.0)
            );
            let mut table = load_module_with_backend("Resume", source, 10_000, backend).unwrap();
            let handle = table.bind(None, "Counted").unwrap();
            let old_count = table
                .resolve(table.bind(None, "EntryCount").unwrap())
                .unwrap()
                .clone();
            let function = table.resolve(handle).unwrap().clone();
            let frame = calc_func::UserInvocationFrame {
                id: 17,
                parent: Some(9),
                read_view: Rc::new(40u64),
                formula_entry: false,
                single_threaded: false,
                full_calculation: None,
            };
            let weak = Rc::downgrade(&frame.read_view);
            let mut activation = function
                .begin_call(&[CalcValue::number(20.0)], frame, &mut Context)
                .unwrap()
                .expect("typed signature");
            assert!(matches!(
                activation.resume(&mut Context, 0).unwrap(),
                calc_func::UserFunctionStep::Suspended
            ));
            for _ in 0..5 {
                assert!(matches!(
                    activation.resume(&mut Context, 1).unwrap(),
                    calc_func::UserFunctionStep::Suspended
                ));
            }
            let replacement=load_module_with_backend("Resume","Public Function Counted(ByVal text As String) As String\n Counted=text\nEnd Function\n",10_000,backend).unwrap();
            table.replace(replacement);
            assert!(table.resolve(handle).is_none());
            assert_eq!(
                table.bind(None, "Counted").unwrap().generation,
                handle.generation + 1
            );
            let mut yields = 0;
            let value = loop {
                match activation.resume(&mut Context, 1).unwrap() {
                    calc_func::UserFunctionStep::Awaiting { .. } => {
                        panic!("VBA fixture has no external provider")
                    }
                    calc_func::UserFunctionStep::Suspended => {
                        yields += 1;
                        assert!(yields < 10_000);
                    }
                    calc_func::UserFunctionStep::Complete(value) => break value,
                }
            };
            assert_eq!(value, CalcValue::number(21.0));
            assert!(yields > 20);
            assert_eq!(old_count.call(&[]).unwrap(), CalcValue::number(1.0));
            assert!(activation.resume(&mut Context, 1).is_err());
            assert!(weak.upgrade().is_some());
            drop(activation);
            assert!(weak.upgrade().is_none());
            assert_eq!(
                table
                    .call(
                        "Counted",
                        &[CalcValue::text(ExcelText::from_utf16_code_units(
                            "new".encode_utf16().collect()
                        ))]
                    )
                    .unwrap(),
                CalcValue::text(ExcelText::from_utf16_code_units(
                    "new".encode_utf16().collect()
                ))
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_adapter_preserves_supported_error_codes_and_rejects_invalid_values() {
        for error in WorksheetErrorCode::all() {
            let value = CalcValue::error(error);
            if error == WorksheetErrorCode::Busy {
                assert!(to_vba(&value).is_err());
            } else {
                assert_eq!(from_vba(to_vba(&value).unwrap()).unwrap(), value);
            }
        }
        let bad_text = CalcValue::text(ExcelText::from_utf16_code_units(vec![0xd800]));
        assert!(to_vba(&bad_text).is_err());
        assert_eq!(to_vba(&CalcValue::missing()).unwrap(), Value::Missing);
        assert!(from_vba(Value::Error(12345)).is_err());
        assert!(from_vba(Value::Number(f64::INFINITY)).is_err());
        assert!(from_vba(Value::Text("x".repeat(32768))).is_err());
    }

    /// dc-p982: a 2x3 worksheet array reaches VBA with a(r, c) the worksheet cell (r, c) (VBA stores
    /// the first dimension fastest), and an array VBA returns comes back with the same cells.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_two_dimensional_array_keeps_its_cells_across_the_vba_route() {
        let source = "Public Function Pick(ByVal v As Variant, ByVal r As Long, ByVal c As Long) As Variant\n Pick = v(r, c)\nEnd Function\nPublic Function Echo(ByVal v As Variant) As Variant\n Echo = v\nEnd Function\nPublic Function Build() As Variant\n Dim a(1 To 2, 1 To 3) As Variant\n a(1, 1) = 11: a(1, 2) = 12: a(1, 3) = 13\n a(2, 1) = 21: a(2, 2) = 22: a(2, 3) = 23\n Build = a\nEnd Function\n";
        let grid = CalcValue::array(
            CalcArray::from_rows(vec![
                vec![11.0, 12.0, 13.0]
                    .into_iter()
                    .map(CalcValue::number)
                    .collect(),
                vec![21.0, 22.0, 23.0]
                    .into_iter()
                    .map(CalcValue::number)
                    .collect(),
            ])
            .unwrap(),
        );
        let mut backends = vec![Backend::Interpreter];
        #[cfg(not(target_arch = "wasm32"))]
        backends.push(Backend::Jit);
        for backend in backends {
            let functions = load_module_with_backend("Grid", source, 10_000, backend).unwrap();
            for (r, c, expected) in [(2.0, 1.0, 21.0), (1.0, 3.0, 13.0), (2.0, 3.0, 23.0)] {
                assert_eq!(
                    functions
                        .call(
                            "Pick",
                            &[grid.clone(), CalcValue::number(r), CalcValue::number(c)]
                        )
                        .unwrap(),
                    CalcValue::number(expected),
                    "{backend:?} Pick({r}, {c})"
                );
            }
            assert_eq!(
                functions.call("Echo", &[grid.clone()]).unwrap(),
                grid,
                "{backend:?} Echo"
            );
            assert_eq!(
                functions.call("Build", &[]).unwrap(),
                grid,
                "{backend:?} Build"
            );
        }
    }

    /// Excel's answers: crates/calc-xll-reference/fixture/vba/simple-udf-cases.json (`SimpleDims`,
    /// `SimpleAsLong`, `SimpleOverflow`, `SimpleNeg("x")`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn one_row_array_arguments_are_one_dimensional_and_an_argument_that_does_not_fit_is_num() {
        let source = "Public Function Dims(ByVal v As Variant) As String\n Dim text As String, upper2 As Long\n text = LBound(v, 1) & \"-\" & UBound(v, 1)\n On Error Resume Next\n upper2 = UBound(v, 2)\n If Err.Number = 0 Then text = text & \"x\" & upper2 Else text = text & \":1d\"\n Dims = text\nEnd Function\nPublic Function AsLong(ByVal x As Long) As Long\n AsLong = x\nEnd Function\nPublic Function Grow(ByVal x As Long) As Long\n Grow = x * 100000\nEnd Function\nPublic Function Neg(ByVal x As Double) As Double\n Neg = -x\nEnd Function\n";
        let functions = load_module("Simple", source, 10_000).unwrap();
        let numbers = |rows: &[&[f64]]| {
            CalcValue::array(
                CalcArray::from_rows(
                    rows.iter()
                        .map(|row| row.iter().map(|n| CalcValue::number(*n)).collect())
                        .collect(),
                )
                .unwrap(),
            )
        };
        let text =
            |s: &str| CalcValue::text(ExcelText::from_utf16_code_units(s.encode_utf16().collect()));
        for (argument, expected) in [
            (numbers(&[&[1.0, 2.0, 3.0]]), "1-3:1d"),
            (numbers(&[&[1.0], &[2.0], &[3.0]]), "1-3x1"),
            (numbers(&[&[1.0, 2.0], &[3.0, 4.0]]), "1-2x2"),
        ] {
            assert_eq!(functions.call("Dims", &[argument]).unwrap(), text(expected));
        }
        let num = CalcValue::error(WorksheetErrorCode::Num);
        assert_eq!(
            functions.call("AsLong", &[CalcValue::number(3e9)]).unwrap(),
            num
        );
        assert_eq!(
            functions
                .call("AsLong", &[CalcValue::number(-3e9)])
                .unwrap(),
            num
        );
        assert_eq!(
            functions.call("AsLong", &[CalcValue::number(2.5)]).unwrap(),
            CalcValue::number(2.0)
        );
        // The body's own overflow and a text that is no number stay VBA errors, which the
        // formula shows as #VALUE!.
        let grow = functions
            .call("Grow", &[CalcValue::number(1e5)])
            .unwrap_err();
        assert!(grow.contains("VBA error 6"), "{grow}");
        let neg = functions.call("Neg", &[text("x")]).unwrap_err();
        assert!(neg.contains("VBA error 13"), "{neg}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn private_functions_are_worksheet_callable_as_in_excel_and_no_main_runs() {
        let source = format!(
            "{}\nPrivate Function Hidden()\n Hidden = 1\nEnd Function\nPublic Sub Main()\n Do\n Loop\nEnd Sub\n",
            EXAMPLE_MODULE
        );
        let functions = load_module("Math", &source, 1000).unwrap();
        // Excel calls a Private function of the workbook from a cell (dc-wti6); Sub procedures
        // are no worksheet functions and `Main` never runs.
        assert_eq!(
            functions.names().collect::<Vec<_>>(),
            ["ADD2", "HIDDEN", "MATH.ADD2", "MATH.HIDDEN"]
        );
        assert_eq!(
            functions
                .call("aDd2", &[CalcValue::number(40.0), CalcValue::number(2.0)])
                .unwrap(),
            CalcValue::number(42.0)
        );
        assert_eq!(
            functions.call("Hidden", &[]).unwrap(),
            CalcValue::number(1.0)
        );
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn explicit_backends_preserve_optional_calls_and_isolated_module_state() {
        let mut backends = vec![Backend::Interpreter];
        #[cfg(not(target_arch = "wasm32"))]
        backends.push(Backend::Jit);
        let source = "Private n As Long\nPublic Function Counter() As Long\n n = n + 1\n Counter = n\nEnd Function\nPublic Function Defaults(Optional x As Long = 7, Optional y As Long = 2) As Long\n Defaults = x + y\nEnd Function\nPublic Function Pack(ParamArray x() As Variant) As Long\n Pack = UBound(x) - LBound(x) + 1\nEnd Function\n";
        for backend in backends {
            let functions = load_module_with_backend("State", source, 1000, backend).unwrap();
            let other = load_module_with_backend("State", source, 1000, backend).unwrap();
            assert_eq!(
                functions.call("Counter", &[]).unwrap(),
                CalcValue::number(1.0)
            );
            assert_eq!(
                functions.call("State.Counter", &[]).unwrap(),
                CalcValue::number(2.0)
            );
            assert_eq!(other.call("Counter", &[]).unwrap(), CalcValue::number(1.0));
            assert_eq!(
                functions.call("Defaults", &[]).unwrap(),
                CalcValue::number(9.0)
            );
            assert_eq!(
                functions
                    .call("Defaults", &[CalcValue::missing(), CalcValue::number(3.0)])
                    .unwrap(),
                CalcValue::number(10.0)
            );
            assert_eq!(functions.call("Pack", &[]).unwrap(), CalcValue::number(0.0));
            assert_eq!(
                functions
                    .call("Pack", &[CalcValue::number(1.0), CalcValue::number(2.0)])
                    .unwrap(),
                CalcValue::number(2.0)
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn external_address_without_metadata_stays_refused_through_a_vba_handler() {
        struct Context {
            caller: CellKey,
            reads: usize,
            refusals: Vec<String>,
        }
        impl UserFunctionContext for Context {
            fn caller(&self) -> Option<CellKey> {
                Some(self.caller)
            }
            fn refuse(&mut self, reason: &'static str) -> String {
                self.refusals.push(reason.into());
                reason.into()
            }
            fn values_of(&mut self, _: &ReferenceLike) -> Result<CalcValue, String> {
                self.reads += 1;
                Err("unexpected value read".into())
            }
            fn worksheet_function(
                &mut self,
                _: &str,
                _: &[CalcValue],
            ) -> Result<CalcValue, String> {
                Err("unexpected worksheet callback".into())
            }
        }
        let mut ids = calc_func::value::IdAllocator::<calc_func::value::SheetId>::new();
        let caller = CellKey::new(ids.issue().unwrap(), 2, 3).unwrap();
        let source = "Public Function AddressProbe() As String\n On Error Resume Next\n AddressProbe = Application.Caller.Address(External:=True)\n AddressProbe = \"caught\"\nEnd Function\n";
        let mut backends = vec![Backend::Interpreter];
        #[cfg(not(target_arch = "wasm32"))]
        backends.push(Backend::Jit);
        for backend in backends {
            let functions = load_module_with_backend("Names", source, 10_000, backend).unwrap();
            let mut context = Context {
                caller,
                reads: 0,
                refusals: Vec::new(),
            };
            let error = functions
                .call_with_context("AddressProbe", &[], &mut context)
                .unwrap_err();
            assert!(
                error.contains("reference names without an admitted metadata view"),
                "{backend:?}: {error}"
            );
            assert_eq!(context.reads, 0, "an address must not read a formula value");
            assert!(!context.refusals.is_empty());
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn volatility_requests_belong_to_the_invocation_context() {
        #[derive(Default)]
        struct Context(Vec<bool>);
        impl UserFunctionContext for Context {
            fn caller(&self) -> Option<CellKey> {
                None
            }
            fn set_volatile(&mut self, value: bool) {
                self.0.push(value);
            }
            fn refuse(&mut self, reason: &'static str) -> String {
                reason.into()
            }
            fn values_of(&mut self, _: &ReferenceLike) -> Result<CalcValue, String> {
                Err("no sheet".into())
            }
            fn worksheet_function(
                &mut self,
                _: &str,
                _: &[CalcValue],
            ) -> Result<CalcValue, String> {
                Err("no callback".into())
            }
        }
        let source = "Private n As Long\nPublic Function Toggle(ByVal flag As Boolean) As Long\n Application.Volatile flag\n n = n + 1\n Toggle = n\nEnd Function\nPublic Function Conditional(ByVal flag As Boolean) As Long\n If flag Then Application.Volatile\n Conditional = n\nEnd Function\nPublic Function Nested() As Long\n Mark\n Nested = n\nEnd Function\nPrivate Sub Mark()\n Application.Volatile True\n Application.Volatile False\nEnd Sub\n";
        let mut backends = vec![Backend::Interpreter];
        #[cfg(not(target_arch = "wasm32"))]
        backends.push(Backend::Jit);
        for backend in backends {
            let functions = load_module_with_backend("Effects", source, 1000, backend).unwrap();
            let mut first = Context::default();
            let mut second = Context::default();
            assert_eq!(
                functions
                    .call_with_context("Toggle", &[CalcValue::logical(true)], &mut first)
                    .unwrap(),
                CalcValue::number(1.0)
            );
            assert_eq!(
                functions
                    .call_with_context("Toggle", &[CalcValue::logical(false)], &mut second)
                    .unwrap(),
                CalcValue::number(2.0)
            );
            assert_eq!(first.0, [true]);
            assert_eq!(second.0, [false]);
            let mut conditional = Context::default();
            functions
                .call_with_context(
                    "Conditional",
                    &[CalcValue::logical(false)],
                    &mut conditional,
                )
                .unwrap();
            assert!(conditional.0.is_empty());
            let mut nested = Context::default();
            functions
                .call_with_context("Nested", &[], &mut nested)
                .unwrap();
            assert_eq!(nested.0, [true, false]);
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn selected_backends_start_once_and_preserve_rich_errors() {
        let source = "Private n As Long\nPublic Function RichError()\n n = n + 1\n On Error GoTo Failed\n Err.Raise 5, \"probe\", \"detail\"\n Exit Function\nFailed:\n RichError = CStr(n) & \":\" & Err.Source & \":\" & Err.Description\nEnd Function\n";
        let selected = load_module("Fallback", source, 1000).unwrap();
        let interpreter =
            load_module_with_backend("Fallback", source, 1000, Backend::Interpreter).unwrap();
        #[cfg(not(target_arch = "wasm32"))]
        let jit = load_module_with_backend("Fallback", source, 1000, Backend::Jit).unwrap();
        let usual = if cfg!(any(target_arch = "x86_64", all(target_os = "macos", target_arch = "aarch64"))) { "Jit" } else { "Interpreter" };
        assert!(format!("{selected:?}").contains(usual), "{selected:?}");
        for n in 1..=2 {
            let expected = CalcValue::text(ExcelText::from_utf16_code_units(
                format!("{n}:probe:detail").encode_utf16().collect(),
            ));
            assert_eq!(selected.call("RichError", &[]).unwrap(), expected);
            assert_eq!(interpreter.call("RichError", &[]).unwrap(), expected);
            #[cfg(not(target_arch = "wasm32"))]
            assert_eq!(jit.call("RichError", &[]).unwrap(), expected);
        }
    }
}

/// The references handed to VBA, each once, found by its place in the list or by what it is: every call that
/// is given a Range looks for it here.
#[derive(Default)]
struct Sheets {
    held: Vec<calc_func::StoredReference>,
    places: std::collections::HashMap<calc_func::StoredReference, u64>,
    /// Whether the host is values-only.
    values_only: bool,
}
impl Sheets {
    fn insert(&mut self, reference: calc_func::StoredReference) -> Range {
        let next = self.held.len() as u64;
        let id = *self.places.entry(reference).or_insert_with_key(|reference| {
            self.held.push(reference.clone());
            next
        });
        Range { id }
    }
    fn get(&self, range: Range) -> Result<calc_func::StoredReference, runtime::ContextError> {
        self.held
            .get(
                usize::try_from(range.id).map_err(|_| {
                    runtime::ContextError::Vba(424, "invalid Range identity".into())
                })?,
            )
            .cloned()
            .ok_or_else(|| runtime::ContextError::Vba(424, "unknown Range identity".into()))
    }
}
fn range_metadata(reference: &ReferenceLike) -> runtime::RangeInfo {
    let first = reference.areas()[0];
    fn cell(at: CellKey) -> String {
        let mut col = at.column();
        let mut name = Vec::new();
        while col > 0 {
            col -= 1;
            name.push(b'A' + (col % 26) as u8);
            col /= 26;
        }
        name.reverse();
        format!(
            "${}${}",
            String::from_utf8(name).expect("ASCII column"),
            at.row()
        )
    }
    let address = reference
        .areas()
        .iter()
        .map(|area| {
            if area.cell_count() == 1 {
                cell(area.first())
            } else {
                format!("{}:{}", cell(area.first()), cell(area.last()))
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    runtime::RangeInfo {
        row: first.first().row(),
        column: first.first().column(),
        rows: first.row_count(),
        columns: first.column_count(),
        cells: reference.areas().iter().map(|area| area.cell_count()).sum(),
        areas: reference.area_count() as u32,
        address,
    }
}
/// `A1`, `$A$1` or `A1:B2` as `((row, column), (row, column))`, rows and columns from 1.
fn parse_a1_area(text: &str) -> Option<((u32, u32), (u32, u32))> {
    fn cell(text: &str) -> Option<(u32, u32)> {
        let text = text.replace('$', "");
        let split = text.find(|c: char| c.is_ascii_digit())?;
        let (letters, digits) = text.split_at(split);
        if letters.is_empty()
            || letters.len() > 3
            || !letters.chars().all(|c| c.is_ascii_alphabetic())
        {
            return None;
        }
        let column = letters.chars().fold(0u32, |n, c| {
            n * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1)
        });
        let row: u32 = digits.parse().ok()?;
        (row >= 1 && column >= 1 && column <= 16384).then_some((row, column))
    }
    let (first, last) = match text.split_once(':') {
        Some((a, b)) => (cell(a.trim())?, cell(b.trim())?),
        None => {
            let one = cell(text.trim())?;
            (one, one)
        }
    };
    Some((
        (first.0.min(last.0), first.1.min(last.1)),
        (first.0.max(last.0), first.1.max(last.1)),
    ))
}

struct ContextBridge<'a> {
    context: RefCell<&'a mut dyn UserFunctionContext>,
    sheets: Rc<RefCell<Sheets>>,
}
impl ContextBridge<'_> {
    fn execution_error(&self, error: runtime::Error) -> String {
        if matches!(
            error,
            runtime::Error::UnsupportedSignature(_)
                | runtime::Error::UnsupportedBackend(_)
                | runtime::Error::BackendUnavailable
        ) {
            let refusal = self.context.borrow_mut().refuse_by(
                "a VBA entry whose signature or backend is not modelled",
                "dc-hsa5.23",
            );
            format!("{refusal}: {error}")
        } else {
            error.to_string()
        }
    }
    fn refuse(&self, reason: &'static str) -> String {
        self.context
            .try_borrow_mut()
            .map(|mut context| context.refuse(reason))
            .unwrap_or_else(|_| "reentrant worksheet capability refusal".into())
    }
    fn range(&self, reference: &ReferenceLike) -> Result<Range, runtime::ContextError> {
        if reference.spans_sheets() {
            return Err(self.refuse("a VBA Range spanning worksheets").into());
        }
        let retained = {
            self.context
                .try_borrow_mut()
                .map_err(|_| "reentrant reference admission")?
                .retain_reference(reference)
        };
        let handle = retained.map_err(|error| self.reference_error(error))?;
        Ok(self.sheets.borrow_mut().insert(handle))
    }
    fn reference_error(&self, error: calc_func::ReferenceHandleError) -> runtime::ContextError {
        match error {
            calc_func::ReferenceHandleError::NotModelledEdit => self
                .context
                .try_borrow_mut()
                .map(|mut context| {
                    context.refuse_by(
                        "a stored Range split across worksheets by an edit",
                        "dc-hsa5.4",
                    )
                })
                .unwrap_or_else(|_| "reentrant reference resolution".into())
                .into(),
            calc_func::ReferenceHandleError::ExpiredView => self
                .context
                .try_borrow_mut()
                .map(|mut context| {
                    context.refuse_by(
                        "creating a stored Range after its invocation view expired",
                        "dc-hsa5.4",
                    )
                })
                .unwrap_or_else(|_| "reentrant reference admission".into())
                .into(),
            _ => runtime::ContextError::Vba(424, format!("stored Range is unavailable: {error}")),
        }
    }
    fn reference(&self, range: Range) -> Result<ReferenceLike, runtime::ContextError> {
        let handle = self.sheets.borrow().get(range)?;
        let resolved = {
            self.context
                .try_borrow_mut()
                .map_err(|_| "reentrant Range resolution")?
                .resolve_reference(&handle)
        };
        resolved.map_err(|error| self.reference_error(error))
    }
    fn argument(&self, value: &CalcValue) -> Result<Value, String> {
        if let Some(reference) = value.as_reference() {
            self.range(reference)
                .map(Value::Range)
                .map_err(|error| error.to_string())
        } else {
            to_vba(value)
                .map_err(|_| self.refuse("a VBA argument outside the supported value surface"))
        }
    }
    fn value(&self, value: &Value) -> Result<CalcValue, runtime::ContextError> {
        match value {
            Value::Range(range) => Ok(CalcValue::reference(self.reference(*range)?)),
            value => from_vba(value.clone()).map_err(Into::into),
        }
    }
}
impl SpreadsheetContext for ContextBridge<'_> {
    fn with_user_context(&self, call: &mut dyn FnMut(&mut dyn UserFunctionContext)) -> bool {
        let Ok(mut guard) = self.context.try_borrow_mut() else {
            return false;
        };
        call(&mut **guard);
        true
    }
    fn stored_reference(&self, range: Range) -> Option<calc_func::StoredReference> {
        self.sheets.borrow().get(range).ok()
    }
    fn refuse(&self, reason: &'static str) -> String {
        ContextBridge::refuse(self, reason)
    }
    fn refuse_by(&self, reason: &'static str, owner: &'static str) -> String {
        self.context
            .try_borrow_mut()
            .map(|mut context| context.refuse_by(reason, owner))
            .unwrap_or_else(|_| format!("reentrant worksheet capability refusal ({owner})"))
    }
    fn caller(&self) -> Option<Range> {
        if self.sheets.borrow().values_only {
            // A values-only host has no calling cell to give: Application.Caller is refused.
            runtime::spreadsheet::record_capability_refusal(NEEDS_A_WORKBOOK);
            return None;
        }
        let caller = self.context.try_borrow().ok()?.caller()?;
        self.range(&ReferenceLike::cell(caller)).ok()
    }
    fn active_sheet_name(&self) -> Result<String, runtime::ContextError> {
        let mut context = self
            .context
            .try_borrow_mut()
            .map_err(|_| "reentrant sheet name read")?;
        let Some(view) = context.user_view() else {
            return Err(runtime::ContextError::Refused(context.refuse(
                "ActiveSheet (the host does not model the user's active sheet)",
            )));
        };
        context.sheet_name(view.active_sheet).map_err(Into::into)
    }
    fn active_range(&self, address: &str) -> Result<Range, runtime::ContextError> {
        let sheet = {
            let context = self
                .context
                .try_borrow()
                .map_err(|_| "reentrant active sheet read")?;
            match context.user_view() {
                Some(view) => view.active_sheet,
                None => {
                    drop(context);
                    return Err(runtime::ContextError::Refused(self.refuse(
                        "ActiveSheet (the host does not model the user's active sheet)",
                    )));
                }
            }
        };
        let Some(((first_row, first_column), (last_row, last_column))) = parse_a1_area(address)
        else {
            return Err(runtime::ContextError::Vba(
                1004,
                format!("Range({address:?}) is not an A1 address"),
            ));
        };
        let area = CellKey::new(sheet, first_row, first_column)
            .and_then(|first| CellKey::new(sheet, last_row, last_column).map(|last| (first, last)))
            .and_then(|(first, last)| calc_func::value::GridArea::new(first, last))
            .map_err(|error| runtime::ContextError::Vba(1004, error.to_string()))?;
        self.range(&ReferenceLike::area(area))
    }
    fn selection(&self) -> Result<Range, runtime::ContextError> {
        let view = self
            .context
            .try_borrow()
            .map_err(|_| "reentrant selection read")?
            .user_view();
        match view {
            Some(view) if !view.areas.is_empty() => ReferenceLike::from_areas(view.areas.to_vec())
                .map_err(|error| runtime::ContextError::Vba(1004, error.to_string()))
                .and_then(|selection| self.range(&selection)),
            Some(view) => self.range(&ReferenceLike::cell(view.selection)),
            None => Err(runtime::ContextError::Refused(
                self.refuse("Selection (the host does not model the user's selection)"),
            )),
        }
    }
    fn metadata(&self, range: Range) -> Result<runtime::RangeInfo, runtime::ContextError> {
        Ok(range_metadata(&self.reference(range)?))
    }
    fn external_address(&self, range: Range) -> Result<String, runtime::ContextError> {
        let reference = self.reference(range)?;
        if reference.area_count() != 1 {
            return Err(self
                .refuse("an external Address of a multi-area Range")
                .into());
        }
        let qualifier = self
            .context
            .try_borrow_mut()
            .map_err(|_| "reentrant reference metadata read")?
            .reference_qualifier(reference.areas()[0].first().sheet())?;
        Ok(format!(
            "{qualifier}!{}",
            range_metadata(&reference).address
        ))
    }
    fn cell(&self, range: Range, row: u32, column: u32) -> Result<Range, runtime::ContextError> {
        let reference = self.reference(range)?;
        let first = reference.areas()[0].first();
        let row = first
            .row()
            .checked_add(row - 1)
            .ok_or_else(|| runtime::ContextError::Vba(1004, "Range row overflow".into()))?;
        let col = first
            .column()
            .checked_add(column - 1)
            .ok_or_else(|| runtime::ContextError::Vba(1004, "Range column overflow".into()))?;
        let cell = CellKey::new(first.sheet(), row, col)
            .map_err(|error| runtime::ContextError::Vba(1004, error.to_string()))?;
        self.range(&ReferenceLike::cell(cell))
    }
    fn area(&self, range: Range, index: u32) -> Result<Range, runtime::ContextError> {
        let reference = self.reference(range)?;
        let area = *reference
            .areas()
            .get(index.saturating_sub(1) as usize)
            .filter(|_| index > 0)
            .ok_or_else(|| {
                runtime::ContextError::Vba(1004, "Range area index out of bounds".into())
            })?;
        self.range(&ReferenceLike::area(area))
    }
    fn read_argument_range(&self, range: Range) -> Result<Value, runtime::ContextError> {
        let reference = self.reference(range)?;
        let value = self
            .context
            .try_borrow_mut()
            .map_err(|_| "reentrant argument read")?
            .argument_values_of(&reference)?;
        to_vba(&value).map_err(|_| {
            self.refuse("a VBA scalar argument outside the supported value surface")
                .into()
        })
    }
    fn read_range(&self, range: Range) -> Result<Value, runtime::ContextError> {
        let reference = self.reference(range)?;
        // Like the workbook object model, Value2 reads the first area in Range order.
        let first_area = ReferenceLike::area(reference.areas()[0]);
        let value = self
            .context
            .try_borrow_mut()
            .map_err(|_| "reentrant worksheet read")?
            .values_of(&first_area)?;
        to_vba(&value).map_err(|_| {
            self.refuse("a Range.Value2 outside the supported value surface")
                .into()
        })
    }
    fn worksheet_function(
        &self,
        name: &str,
        args: &[Value],
    ) -> Result<Value, runtime::ContextError> {
        let name = name.to_ascii_uppercase();
        let valid = match name.as_str() {
            "SUM" | "MIN" | "MAX" | "AVERAGE" => (1..=30).contains(&args.len()),
            "MATCH" => (2..=3).contains(&args.len()),
            _ => {
                return Err(self
                    .refuse("a worksheet callback outside the measured VBA host surface")
                    .into());
            }
        };
        if !valid {
            return Err(self
                .refuse("a worksheet callback argument count outside the supported host surface")
                .into());
        }
        let arguments = args
            .iter()
            .map(|value| self.value(value))
            .collect::<Result<Vec<_>, _>>()?;
        if arguments.iter().any(|value| {
            value
                .as_reference()
                .is_some_and(|reference| reference.area_count() != 1)
        }) {
            return Err(self
                .refuse("a worksheet callback over multiple Range areas")
                .into());
        }
        let value = self
            .context
            .try_borrow_mut()
            .map_err(|_| "reentrant worksheet callback")?
            .worksheet_function(&name, &arguments)?;
        if value.as_reference().is_some() {
            return Err(self.refuse("a reference-valued worksheet callback").into());
        }
        to_vba(&value).map_err(|_| {
            self.refuse("a worksheet callback result outside the supported value surface")
                .into()
        })
    }
    fn set_volatile(&self, value: bool) -> Result<(), runtime::ContextError> {
        self.context
            .try_borrow_mut()
            .map_err(|_| "reentrant volatility request")?
            .set_volatile(value);
        Ok(())
    }
}

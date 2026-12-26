//! The V8 backend (`engine-v8`, dc-17spk.24): one isolate per add-in, native only.
//!
//! Bounds: a watchdog thread terminates execution at the wall deadline; the heap ceiling is V8's
//! own old-space limit (never below [`HEAP_FLOOR`], the least V8 can start a context in) plus a
//! near-limit callback that terminates instead of aborting; ArrayBuffer backing stores come from
//! an allocator that refuses past `heap_bytes`, so a guest cannot hide memory outside the heap.
//! The guest has no I/O, no module loader (a module may import nothing) and no host bridge.

use crate::office_api::OFFICE_API;
use crate::{
    Dimensionality, ExecLimits, FunctionSpec, FunctionsMetadata, JsArgument, JsEngine, JsHostError,
    JsInvocation,
};
use calc_value::{
    ArrayShape, CalcArray, CalcValue, CoreRef, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText,
    MAX_COLUMNS, MAX_ROWS, WorksheetErrorCode as W,
};
use std::{
    ffi::c_void,
    sync::{
        Arc, Condvar, Mutex, Once,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Instant,
};

/// The smallest heap ceiling V8 can start a context under.
const HEAP_FLOOR: usize = 16 * 1024 * 1024;

fn initialise() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        v8::V8::initialize_platform(v8::new_default_platform(0, false).make_shared());
        v8::V8::initialize();
    });
}

// ---- ArrayBuffer memory ceiling ---------------------------------------------------------------

struct Budget {
    used: AtomicUsize,
    limit: usize,
}

unsafe extern "C" fn budget_allocate(budget: &Budget, len: usize) -> *mut c_void {
    reserve(budget, len, true)
}
unsafe extern "C" fn budget_allocate_uninitialized(budget: &Budget, len: usize) -> *mut c_void {
    reserve(budget, len, false)
}
fn reserve(budget: &Budget, len: usize, zeroed: bool) -> *mut c_void {
    // Never past the limit, not even for the moment that another of V8's threads would see.
    let within = |used: usize| used.checked_add(len).filter(|used| *used <= budget.limit);
    if budget.used.fetch_update(Ordering::SeqCst, Ordering::SeqCst, within).is_err() {
        return std::ptr::null_mut();
    }
    let Ok(layout) = std::alloc::Layout::from_size_align(len.max(1), 16) else {
        budget.used.fetch_sub(len, Ordering::SeqCst);
        return std::ptr::null_mut();
    };
    let pointer = unsafe {
        if zeroed { std::alloc::alloc_zeroed(layout) } else { std::alloc::alloc(layout) }
    };
    if pointer.is_null() {
        budget.used.fetch_sub(len, Ordering::SeqCst);
    }
    pointer.cast()
}
unsafe extern "C" fn budget_free(budget: &Budget, data: *mut c_void, len: usize) {
    if data.is_null() {
        return;
    }
    budget.used.fetch_sub(len, Ordering::SeqCst);
    // reserve() made this block with the same layout.
    if let Ok(layout) = std::alloc::Layout::from_size_align(len.max(1), 16) {
        unsafe { std::alloc::dealloc(data.cast(), layout) };
    }
}
unsafe extern "C" fn budget_drop(budget: *const Budget) {
    drop(unsafe { Arc::from_raw(budget) });
}
static BUDGET_VTABLE: v8::RustAllocatorVtable<Budget> = v8::RustAllocatorVtable {
    allocate: budget_allocate,
    allocate_uninitialized: budget_allocate_uninitialized,
    free: budget_free,
    drop: budget_drop,
};

// ---- termination ------------------------------------------------------------------------------

/// What stopped the guest.
#[derive(Default)]
struct Stop {
    timed_out: AtomicBool,
    heap_exhausted: AtomicBool,
}

struct HeapWatch {
    handle: v8::IsolateHandle,
    stop: Arc<Stop>,
}

unsafe extern "C" fn near_heap_limit(data: *mut c_void, current: usize, _initial: usize) -> usize {
    let watch = unsafe { &*(data as *const HeapWatch) };
    watch.stop.heap_exhausted.store(true, Ordering::SeqCst);
    watch.handle.terminate_execution();
    // Room to unwind; the isolate is terminating.
    current.saturating_add(8 * 1024 * 1024)
}

/// Terminates the isolate at `end` unless dropped first.
struct Watchdog {
    done: Arc<(Mutex<bool>, Condvar)>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Watchdog {
    fn arm(handle: v8::IsolateHandle, end: Instant, stop: Arc<Stop>) -> Result<Watchdog, JsHostError> {
        let done = Arc::new((Mutex::new(false), Condvar::new()));
        let signal = Arc::clone(&done);
        let watch = move || {
            let (lock, wake) = &*signal;
            let mut finished = lock.lock().unwrap_or_else(|e| e.into_inner());
            while !*finished {
                let now = Instant::now();
                if now >= end {
                    stop.timed_out.store(true, Ordering::SeqCst);
                    handle.terminate_execution();
                    return;
                }
                finished = wake.wait_timeout(finished, end - now).unwrap_or_else(|e| e.into_inner()).0;
            }
        };
        let thread = std::thread::Builder::new()
            .spawn(watch)
            .map_err(|why| JsHostError::Execution(format!("no thread to watch the time: {why}")))?;
        Ok(Watchdog { done, thread: Some(thread) })
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        let (lock, wake) = &*self.done;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        wake.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A module graph of one file: every import is refused.
fn no_imports<'a>(
    _context: v8::Local<'a, v8::Context>,
    _specifier: v8::Local<'a, v8::String>,
    _attributes: v8::Local<'a, v8::FixedArray>,
    _referrer: v8::Local<'a, v8::Module>,
) -> Option<v8::Local<'a, v8::Module>> {
    None
}

// ---- the engine -------------------------------------------------------------------------------

/// V8 runs one add-in in its own isolate, bounded by wall time, heap and ArrayBuffer memory.
pub struct V8 {
    limits: ExecLimits,
    realm: Option<Realm>,
}

struct Realm {
    // Globals must drop before their isolate.
    helpers: v8::Global<v8::Object>,
    context: v8::Global<v8::Context>,
    isolate: v8::OwnedIsolate,
    stop: Arc<Stop>,
    _watch: Box<HeapWatch>,
}

impl std::fmt::Debug for V8 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("V8").field("limits", &self.limits).field("loaded", &self.realm.is_some()).finish()
    }
}

impl V8 {
    /// Create an unloaded runtime configuration. Loading allocates the isolate.
    pub fn new(limits: ExecLimits) -> Self {
        Self { limits, realm: None }
    }
}

fn registration(message: impl Into<String>) -> JsHostError {
    JsHostError::Registration(message.into())
}

fn end_time(limits: ExecLimits) -> Result<Instant, JsHostError> {
    Instant::now().checked_add(limits.time).ok_or(JsHostError::Timeout)
}

fn string<'s>(scope: &v8::PinScope<'s, '_>, text: &str) -> Result<v8::Local<'s, v8::String>, JsHostError> {
    v8::String::new(scope, text).ok_or_else(|| registration("text too long for V8"))
}

fn property<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: v8::Local<'s, v8::Object>,
    name: &str,
) -> Result<v8::Local<'s, v8::Value>, JsHostError> {
    let key = string(scope, name)?;
    object.get(scope, key.into()).ok_or_else(|| registration(format!("helper {name} is missing")))
}

fn helper<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    helpers: v8::Local<'s, v8::Object>,
    name: &str,
) -> Result<v8::Local<'s, v8::Function>, JsHostError> {
    property(scope, helpers, name)?
        .try_into()
        .map_err(|_| registration(format!("helper {name} is not a function")))
}

impl JsEngine for V8 {
    fn load_module(&mut self, id: &str, source: &str) -> Result<(), JsHostError> {
        if self.realm.is_some() {
            return Err(registration("one script per add-in runtime"));
        }
        if self.limits.heap_bytes == 0 || source.len() > self.limits.heap_bytes {
            return Err(registration("script exceeds the JavaScript heap limit"));
        }
        let end = end_time(self.limits)?;
        initialise();
        let budget = Arc::new(Budget { used: AtomicUsize::new(0), limit: self.limits.heap_bytes });
        let allocator = unsafe { v8::new_rust_allocator(Arc::into_raw(budget), &BUDGET_VTABLE) };
        let params = v8::CreateParams::default()
            .heap_limits(0, self.limits.heap_bytes.max(HEAP_FLOOR))
            .array_buffer_allocator(allocator.make_shared());
        // Dropped after the isolate, also when the script does not load: the isolate's callback points at it.
        let watch;
        let mut isolate = v8::Isolate::new(params);
        let stop = Arc::new(Stop::default());
        watch = Box::new(HeapWatch { handle: isolate.thread_safe_handle(), stop: Arc::clone(&stop) });
        isolate.add_near_heap_limit_callback(near_heap_limit, &*watch as *const HeapWatch as *mut c_void);
        let handle = isolate.thread_safe_handle();
        let outcome = {
            v8::scope!(let scope, &mut isolate);
            let context = v8::Context::new(scope, Default::default());
            let mut entered = v8::ContextScope::new(scope, context);
        let scope = &mut entered;
            v8::tc_scope!(let tc, scope);
            (|| {
                let api = string(tc, OFFICE_API)?;
                let compiled = v8::Script::compile(tc, api, None).ok_or_else(|| registration("Office API did not compile"))?;
                let helpers: v8::Local<v8::Object> = compiled
                    .run(tc)
                    .and_then(|v| v.try_into().ok())
                    .ok_or_else(|| registration("Office API did not run"))?;
                // The deadline covers the add-in's own code, not V8's start-up.
                let _watchdog = Watchdog::arm(handle, end, Arc::clone(&stop))?;
                let text = string(tc, source)?;
                let name = string(tc, id)?;
                let module = id.ends_with(".mjs");
                let origin = v8::ScriptOrigin::new(
                    tc, name.into(), 0, 0, false, 0, None, false, false, module, None,
                );
                if module {
                    let mut source = v8::script_compiler::Source::new(text, Some(&origin));
                    let compiled = v8::script_compiler::compile_module(tc, &mut source)
                        .ok_or_else(|| failure(tc, &stop, true))?;
                    if compiled.instantiate_module(tc, no_imports) != Some(true) {
                        return Err(failure(tc, &stop, true));
                    }
                    let evaluated = compiled.evaluate(tc).ok_or_else(|| failure(tc, &stop, true))?;
                    let promise = v8::Local::<v8::Promise>::try_from(evaluated)
                        .map_err(|_| registration("module evaluation did not return a promise"))?;
                    match promise.state() {
                        v8::PromiseState::Fulfilled => {}
                        v8::PromiseState::Rejected => {
                            let reason = promise.result(tc).to_rust_string_lossy(tc);
                            return Err(if stop.timed_out.load(Ordering::SeqCst) {
                                JsHostError::Timeout
                            } else {
                                registration(reason)
                            });
                        }
                        v8::PromiseState::Pending => {
                            return Err(JsHostError::Deferred {
                                reason: "asynchronous JavaScript module initialization",
                                owner: "dc-26wtr.6",
                            });
                        }
                    }
                } else {
                    let script = v8::Script::compile(tc, text, Some(&origin));
                    if script.and_then(|s| s.run(tc)).is_none() {
                        return Err(failure(tc, &stop, true));
                    }
                }
                let seal = helper(tc, helpers, "seal")?;
                let this: v8::Local<v8::Value> = helpers.into();
                if seal.call(tc, this, &[]).is_none() {
                    return Err(failure(tc, &stop, true));
                }
                Ok((v8::Global::new(tc, context), v8::Global::new(tc, helpers)))
            })()
        };
        let (context, helpers) = outcome?;
        self.realm = Some(Realm { helpers, context, isolate, stop, _watch: watch });
        Ok(())
    }

    fn register_functions(&mut self, metadata: &FunctionsMetadata) -> Result<(), JsHostError> {
        let realm = self.realm.as_mut().ok_or_else(|| registration("load the script first"))?;
        let Realm { helpers, context, isolate, .. } = realm;
        v8::scope!(let scope, isolate);
        let context = v8::Local::new(scope, &*context);
        let mut entered = v8::ContextScope::new(scope, context);
        let scope = &mut entered;
        let helpers = v8::Local::new(scope, &*helpers);
        let has = helper(scope, helpers, "has")?;
        for spec in &metadata.functions {
            let id: v8::Local<v8::Value> = string(scope, &spec.id.to_ascii_uppercase())?.into();
            let found = has
                .call(scope, helpers.into(), &[id])
                .ok_or_else(|| registration("association lookup failed"))?;
            if !found.is_true() {
                return Err(registration(format!("{} has no CustomFunctions.associate entry", spec.id)));
            }
        }
        Ok(())
    }

    fn invoke_sync(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
    ) -> Result<CalcValue, JsHostError> {
        let end = end_time(self.limits)?;
        let output_bytes = self.limits.heap_bytes;
        let realm = self.realm.as_mut().ok_or_else(|| registration("load the script first"))?;
        let Realm { helpers, context, isolate, stop, _watch: watch } = realm;
        stop.timed_out.store(false, Ordering::SeqCst);
        isolate.cancel_terminate_execution();
        if stop.heap_exhausted.load(Ordering::SeqCst) {
            // The callback raised the ceiling so that the call could end. It goes back, unless the script keeps what
            // filled the heap.
            let ceiling = self.limits.heap_bytes.max(HEAP_FLOOR);
            isolate.low_memory_notification();
            if isolate.get_heap_statistics().used_heap_size() > ceiling / 4 * 3 {
                return Err(JsHostError::Execution("JavaScript heap limit exceeded".into()));
            }
            isolate.remove_near_heap_limit_callback(near_heap_limit, ceiling);
            isolate.add_near_heap_limit_callback(near_heap_limit, &**watch as *const HeapWatch as *mut c_void);
            stop.heap_exhausted.store(false, Ordering::SeqCst);
        }
        let _watchdog = Watchdog::arm(isolate.thread_safe_handle(), end, Arc::clone(stop))?;
        v8::scope!(let scope, isolate);
        let context = v8::Local::new(scope, &*context);
        let mut entered = v8::ContextScope::new(scope, context);
        let scope = &mut entered;
        let helpers = v8::Local::new(scope, &*helpers);
        v8::tc_scope!(let tc, scope);
        let mut bridge = Bridge { helpers, end, stop, output_bytes };
        let outcome = bridge.invoke(tc, spec, arguments, invocation);
        let result = match outcome {
            Ok(value) => value,
            Err(Failure::Host(error)) => Err(error),
            Err(Failure::Guest) => {
                // An Office error object thrown by the function is a worksheet error value.
                let stopped = stop.timed_out.load(Ordering::SeqCst) || stop.heap_exhausted.load(Ordering::SeqCst);
                let thrown = if stopped { None } else { tc.exception() };
                match thrown.map(|t| bridge.returned_error(tc, t)) {
                    Some(Ok(Some(code))) => Ok(CalcValue::error(code)),
                    _ => Err(failure(tc, stop, false)),
                }
            }
        };
        result
    }
}

enum Failure {
    Host(JsHostError),
    /// The guest threw, was terminated or ran out of memory; the try-catch says which.
    Guest,
}

impl From<JsHostError> for Failure {
    fn from(error: JsHostError) -> Self {
        Failure::Host(error)
    }
}

/// The host error for a guest that did not complete.
fn failure(tc: &mut v8::PinnedRef<'_, v8::TryCatch<'_, '_, v8::HandleScope<'_>>>, stop: &Stop, loading: bool) -> JsHostError {
    if stop.timed_out.load(Ordering::SeqCst) {
        return JsHostError::Timeout;
    }
    if stop.heap_exhausted.load(Ordering::SeqCst) {
        return JsHostError::Execution("JavaScript heap limit exceeded".into());
    }
    let message = tc
        .exception()
        .map(|e| e.to_rust_string_lossy(tc))
        .unwrap_or_else(|| "JavaScript did not complete".into());
    if loading {
        registration(message)
    } else {
        JsHostError::Execution(message)
    }
}

struct Bridge<'a, 's> {
    helpers: v8::Local<'s, v8::Object>,
    end: Instant,
    stop: &'a Stop,
    output_bytes: usize,
}

type Tc<'a, 's> = v8::PinnedRef<'a, v8::TryCatch<'s, 's, v8::HandleScope<'s>>>;

impl<'a, 's> Bridge<'a, 's> {
    fn invoke(
        &mut self,
        scope: &mut v8::PinScope<'s, '_>,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
    ) -> Result<Result<CalcValue, JsHostError>, Failure> {
        let lookup = helper(scope, self.helpers, "lookup")?;
        let id: v8::Local<v8::Value> = string(scope, &spec.id.to_ascii_uppercase())?.into();
        let function: v8::Local<v8::Function> = lookup
            .call(scope, self.helpers.into(), &[id])
            .and_then(|f| f.try_into().ok())
            .ok_or(Failure::Guest)?;
        let mut args = Vec::with_capacity(arguments.len() + 1);
        for argument in arguments {
            args.push(match argument {
                JsArgument::Value(value) => self.input(scope, value, true)?,
                JsArgument::Repeating(values) => {
                    let array = self.new_array(scope)?;
                    for (i, value) in values.iter().enumerate() {
                        let element = self.input(scope, value, true)?;
                        self.put(scope, array, i, element)?;
                    }
                    array.into()
                }
            });
        }
        args.push(self.invocation(scope, invocation)?);
        let receiver: v8::Local<v8::Value> = v8::undefined(scope).into();
        let Some(value) = function.call(scope, receiver, &args) else {
            return Err(Failure::Guest);
        };
        if value.is_promise() {
            return Ok(Err(JsHostError::Deferred {
                reason: "JavaScript custom functions that return a Promise",
                owner: "dc-26wtr.6",
            }));
        }
        Ok(Ok(self.output(scope, value, spec.result.dimensionality)?))
    }

    fn call(
        &self,
        scope: &mut v8::PinScope<'s, '_>,
        name: &str,
        args: &[v8::Local<'s, v8::Value>],
    ) -> Result<v8::Local<'s, v8::Value>, Failure> {
        let function = helper(scope, self.helpers, name)?;
        function.call(scope, self.helpers.into(), args).ok_or(Failure::Guest)
    }

    fn new_array(&self, scope: &mut v8::PinScope<'s, '_>) -> Result<v8::Local<'s, v8::Object>, Failure> {
        self.call(scope, "newArray", &[])?.try_into().map_err(|_| Failure::Guest)
    }

    fn put(
        &self,
        scope: &mut v8::PinScope<'s, '_>,
        array: v8::Local<'s, v8::Object>,
        index: usize,
        value: v8::Local<'s, v8::Value>,
    ) -> Result<(), Failure> {
        let at: v8::Local<v8::Value> = v8::Number::new(scope, index as f64).into();
        self.call(scope, "put", &[array.into(), at, value])?;
        Ok(())
    }

    fn invocation(&self, scope: &mut v8::PinScope<'s, '_>, data: &JsInvocation) -> Result<v8::Local<'s, v8::Value>, Failure> {
        let object = v8::Object::with_prototype_and_properties(scope, v8::null(scope).into(), &[], &[]);
        let set = |scope: &mut v8::PinScope<'s, '_>, name: &str, value: v8::Local<'s, v8::Value>| -> Result<(), Failure> {
            let key = string(scope, name)?;
            object.create_data_property(scope, key.into(), value).ok_or(Failure::Guest)?;
            Ok(())
        };
        let name: v8::Local<v8::Value> = string(scope, &data.function_name)?.into();
        set(scope, "functionName", name)?;
        set(scope, "isInValuePreview", v8::Boolean::new(scope, false).into())?;
        if let Some(address) = &data.address {
            let address: v8::Local<v8::Value> = string(scope, address)?.into();
            set(scope, "address", address)?;
        }
        if let Some(addresses) = &data.parameter_addresses {
            let array = self.new_array(scope)?;
            for (index, address) in addresses.iter().enumerate() {
                let element: v8::Local<v8::Value> = match address {
                    Some(text) => string(scope, text)?.into(),
                    None => v8::null(scope).into(),
                };
                self.put(scope, array, index, element)?;
            }
            set(scope, "parameterAddresses", array.into())?;
        }
        Ok(object.into())
    }

    fn input(&self, scope: &mut v8::PinScope<'s, '_>, value: &CalcValue, may_be_matrix: bool) -> Result<v8::Local<'s, v8::Value>, Failure> {
        if Instant::now() >= self.end {
            self.stop.timed_out.store(true, Ordering::SeqCst);
            return Err(Failure::Host(JsHostError::Timeout));
        }
        Ok(match value.core_ref() {
            CoreRef::Number(n) => v8::Number::new(scope, n).into(),
            CoreRef::Logical(b) => v8::Boolean::new(scope, b).into(),
            CoreRef::Empty | CoreRef::Missing => v8::null(scope).into(),
            CoreRef::Text(text) => v8::String::new_from_two_byte(scope, text.utf16_code_units(), v8::NewStringType::Normal)
                .ok_or_else(|| Failure::Host(JsHostError::Execution("argument text too long".into())))?
                .into(),
            CoreRef::Error(code) => {
                let code: v8::Local<v8::Value> = string(scope, code.excel_spelling())?.into();
                self.call(scope, "makeError", &[code])?
            }
            CoreRef::Array(array) if may_be_matrix => {
                let outer = self.new_array(scope)?;
                for i in 0..array.shape().rows {
                    let row = array.row_slice(i).expect("row in bounds"); // ubs:ignore - i < rows.
                    let inner = self.new_array(scope)?;
                    for (j, cell) in row.iter().enumerate() {
                        let element = self.input(scope, cell, false)?;
                        self.put(scope, inner, j, element)?;
                    }
                    self.put(scope, outer, i, inner.into())?;
                }
                outer.into()
            }
            _ => return Err(conversion("expected a scalar worksheet value")),
        })
    }

    fn output(&mut self, scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>, shape: Dimensionality) -> Result<CalcValue, Failure> {
        if shape == Dimensionality::Matrix && self.is_array(scope, value)? {
            return self.matrix(scope, value);
        }
        self.scalar(scope, value)
    }

    fn is_array(&self, scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>) -> Result<bool, Failure> {
        Ok(self.call(scope, "isArray", &[value])?.is_true())
    }

    fn length(&self, scope: &mut v8::PinScope<'s, '_>, array: v8::Local<'s, v8::Value>) -> Result<u32, Failure> {
        let length = self.call(scope, "length", &[array])?;
        length.number_value(scope).map(|n| n as u32).ok_or(Failure::Guest)
    }

    fn at(&self, scope: &mut v8::PinScope<'s, '_>, array: v8::Local<'s, v8::Value>, index: u32) -> Result<v8::Local<'s, v8::Value>, Failure> {
        let index: v8::Local<v8::Value> = v8::Number::new(scope, f64::from(index)).into();
        self.call(scope, "at", &[array, index])
    }

    fn matrix(&mut self, scope: &mut v8::PinScope<'s, '_>, array: v8::Local<'s, v8::Value>) -> Result<CalcValue, Failure> {
        let rows = self.length(scope, array)?;
        if rows == 0 {
            return Ok(CalcValue::error(W::Calc));
        }
        if rows > MAX_ROWS {
            return Err(conversion("matrix exceeds Excel's row limit"));
        }
        let mut cells = Vec::new();
        let mut cols = 0;
        for i in 0..rows {
            let row = self.at(scope, array, i)?;
            if !self.is_array(scope, row)? {
                return Err(conversion("matrix rows must be arrays"));
            }
            let width = self.length(scope, row)?;
            if i == 0 {
                cols = width;
                if cols == 0 || cols > MAX_COLUMNS {
                    return Err(conversion("invalid matrix width"));
                }
            }
            if cols != width {
                return Err(conversion("matrix rows differ in length"));
            }
            for j in 0..cols {
                let cell = self.at(scope, row, j)?;
                cells.push(self.scalar(scope, cell)?);
            }
        }
        let shape = ArrayShape { rows: rows as usize, cols: cols as usize };
        CalcArray::new(shape, cells).map(CalcValue::array).ok_or_else(|| conversion("invalid matrix"))
    }

    fn scalar(&mut self, scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>) -> Result<CalcValue, Failure> {
        self.charge(size_of::<CalcValue>())?;
        if value.is_number() {
            let n = value.number_value(scope).ok_or(Failure::Guest)?;
            return Ok(if n.is_finite() { CalcValue::number(n) } else { CalcValue::error(W::Num) });
        }
        if value.is_boolean() {
            return Ok(CalcValue::logical(value.is_true()));
        }
        if let Ok(text) = v8::Local::<v8::String>::try_from(value) {
            let length = text.length();
            if length > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
                return Err(conversion("custom function text exceeds Excel's cell limit"));
            }
            self.charge(length * 2)?;
            let mut units = vec![0u16; length];
            text.write_v2(scope, 0, &mut units, v8::WriteFlags::empty());
            return Ok(CalcValue::text(ExcelText::from_utf16_code_units(units)));
        }
        if value.is_null_or_undefined() {
            return Ok(CalcValue::empty());
        }
        if let Some(code) = self.returned_error(scope, value)? {
            return Ok(CalcValue::error(code));
        }
        Err(conversion("expected a scalar worksheet result"))
    }

    fn returned_error(&self, scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>) -> Result<Option<W>, Failure> {
        let code = self.call(scope, "errorCode", &[value])?;
        let Ok(code) = v8::Local::<v8::String>::try_from(code) else {
            return Ok(None);
        };
        Ok(match code.to_rust_string_lossy(scope).as_str() {
            "#NULL!" => Some(W::Null),
            "#DIV/0!" => Some(W::Div0),
            "#VALUE!" => Some(W::Value),
            "#REF!" => Some(W::Ref),
            "#NAME?" => Some(W::Name),
            "#NUM!" => Some(W::Num),
            "#N/A" => Some(W::NA),
            _ => None,
        })
    }

    fn charge(&mut self, bytes: usize) -> Result<(), Failure> {
        self.output_bytes = self
            .output_bytes
            .checked_sub(bytes)
            .ok_or_else(|| conversion("result exceeds the custom function memory limit"))?;
        Ok(())
    }
}

fn conversion(message: &'static str) -> Failure {
    Failure::Host(JsHostError::Execution(format!("JavaScript worksheet value: {message}")))
}

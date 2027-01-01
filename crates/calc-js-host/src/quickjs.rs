use crate::{
    Dimensionality, ExecLimits, FunctionSpec, FunctionsMetadata, JsArgument, JsEngine, JsHostError,
    JsInvocation, JsSettled, JsStart,
};
use calc_value::{
    ArrayShape, CalcArray, CalcValue, CoreRef, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText,
    MAX_COLUMNS, MAX_ROWS, WorksheetErrorCode as W,
};
use rquickjs::{
    Array, Context, Ctx, Error, Function, IntoJs, Module, Object, Persistent, Runtime, TypedArray,
    Value, context::EvalOptions, function::Args, object::Property,
};
use crate::office_api::OFFICE_API;
use std::{cell::Cell, collections::{BTreeMap, BTreeSet}, rc::Rc, time::Instant};

/// QuickJS runs one add-in in a native, bounded runtime with no host I/O or module loader.
pub struct QuickJs {
    limits: ExecLimits,
    waits: bool,
    realm: Option<Realm>,
    /// The shape each open request's result may have.
    open: BTreeMap<u64, Dimensionality>,
    /// Those of them that settle again and again.
    streams: BTreeSet<u64>,
}

/// What an engine that waits for Promises has beside [`OFFICE_API`]: the open requests, and the timers and the
/// console that a script expects of a browser. Nothing here runs by itself. [`JsEngine::take_settled`] runs the
/// timers that are due and the jobs of the Promises.
const LATER: &str = r#"
(errorCode => {
    const clock = Date.now, nothing = () => {};
    const call = Function.prototype.call.bind(Function.prototype.call);
    const then = Promise.prototype.then;
    const waiting = new Map(), settled = [], timers = new Map();
    let last = 0;
    const settle = (request, ok, value) => {
        if (waiting.delete(request)) settled.push([request, ok, value]);
    };
    // Of the values a streaming function gives in one turn only the last counts.
    const push = (request, info, ok, value) => {
        if (waiting.get(request) !== info) return;
        const at = settled.findIndex(entry => entry[0] === request);
        if (at >= 0) settled.splice(at, 1);
        settled.push([request, ok, value]);
    };
    const timer = (run, wait, every, args) => {
        if (typeof run !== "function") throw new TypeError("a timer needs a function");
        wait = Math.max(every ? 1 : 0, Number(wait) || 0);
        timers.set(++last, { run, args, due: clock() + wait, every: every ? wait : 0 });
        return last;
    };
    const drop = number => { timers.delete(number); };
    Object.assign(globalThis, {
        setTimeout: (run, wait, ...args) => timer(run, wait, false, args),
        setInterval: (run, wait, ...args) => timer(run, wait, true, args),
        clearTimeout: drop,
        clearInterval: drop,
        queueMicrotask: run => { call(then, Promise.resolve(), run); },
    });
    globalThis.console ??= Object.fromEntries(
        ["log", "info", "warn", "error", "debug", "trace"].map(name => [name, nothing]));
    return {
        stream(request, info) {
            waiting.set(request, info);
            info.setResult = value => push(request, info, true, value);
        },
        fail(request, thrown) { push(request, waiting.get(request), errorCode(thrown) !== undefined, thrown); },
        wait(request, info, promise) {
            waiting.set(request, info);
            call(then, promise, value => settle(request, true, value),
                why => settle(request, errorCode(why) !== undefined, why));
        },
        cancel(request) {
            const info = waiting.get(request);
            waiting.delete(request);
            if (info && typeof info.onCanceled === "function") info.onCanceled();
        },
        busy: () => waiting.size > 0 || timers.size > 0 || settled.length > 0,
        due() {
            const now = clock();
            let first;
            for (const [number, timer] of timers) {
                if (timer.due <= now && (!first || timer.due < first[1].due)) first = [number, timer];
            }
            return first && first[0];
        },
        fire(number) {
            const timer = timers.get(number);
            if (timer.every) timer.due = clock() + timer.every;
            else timers.delete(number);
            timer.run(...timer.args);
        },
        take: () => settled.splice(0),
        // A script that ran too long gets no further turns for what it had going.
        stop() { timers.clear(); waiting.clear(); settled.length = 0; },
    };
})
"#;

struct Realm {
    // Persistent values must be dropped before their runtime.
    helpers: Persistent<Object<'static>>,
    later: Option<Persistent<Object<'static>>>,
    context: Context,
    _runtime: Runtime,
    deadline: Rc<Cell<Option<Instant>>>,
    interrupted: Rc<Cell<bool>>,
}

struct ClearDeadline<'a>(&'a Cell<Option<Instant>>);

impl<'a> ClearDeadline<'a> {
    fn arm(deadline: &'a Cell<Option<Instant>>, end: Instant) -> Self {
        deadline.set(Some(end));
        Self(deadline)
    }
}

impl Drop for ClearDeadline<'_> {
    fn drop(&mut self) {
        self.0.set(None);
    }
}

impl Realm {
    fn with_invocation_deadline<T>(&self, end: Instant, invoke: impl FnOnce() -> T) -> T {
        self.interrupted.set(false);
        let _clear = ClearDeadline::arm(&self.deadline, end);
        invoke()
    }
}

impl std::fmt::Debug for QuickJs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QuickJs")
            .field("limits", &self.limits)
            .field("loaded", &self.realm.is_some())
            .finish()
    }
}

impl QuickJs {
    /// Create an unloaded runtime configuration. Loading allocates the isolate.
    pub fn new(limits: ExecLimits) -> Self {
        Self {
            limits,
            waits: false,
            realm: None,
            open: BTreeMap::new(),
            streams: BTreeSet::new(),
        }
    }

    /// Take functions that return a Promise or stream values, and give the script timers. The program must ask
    /// [`JsEngine::take_settled`] again and again, which is when the script's timers and jobs run.
    pub fn waiting_for_promises(mut self) -> Self {
        self.waits = true;
        self
    }

    fn run(
        &self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
        request: Option<u64>,
    ) -> Result<JsStart, JsHostError> {
        let realm = self.realm()?;
        let end = end_time(self.limits)?;
        realm.with_invocation_deadline(end, || {
            realm.context.with(|ctx| {
                let result = Bridge::new(&ctx, realm, self.limits, end)
                    .and_then(|mut bridge| bridge.invoke(spec, arguments, invocation, request));
                result.unwrap_or_else(|error| Err(failed(&ctx, realm, error)))
            })
        })
    }

    /// Run the timers that are due and the jobs they and the settled Promises leave, and take what is ready.
    fn turn(&self) -> Result<Vec<JsSettled>, JsHostError> {
        let realm = self.realm()?;
        let Some(later) = &realm.later else { return Ok(Vec::new()) };
        let end = end_time(self.limits)?;
        realm.with_invocation_deadline(end, || {
            realm.context.with(|ctx| {
                let run = || {
                    let later = later.clone().restore(&ctx)?;
                    if !later.get::<_, Function>("busy")?.call::<_, bool>(())? {
                        return Ok(Vec::new());
                    }
                    let (due, fire): (Function, Function) = (later.get("due")?, later.get("fire")?);
                    loop {
                        while !realm.interrupted.get() && ctx.execute_pending_job() {}
                        let Some(number) = due.call::<_, Option<f64>>(())? else { break };
                        if let Err(Error::Exception) = fire.call::<_, ()>((number,)) {
                            // The timer's own fault, with nobody to tell.
                            ctx.catch();
                        }
                        if realm.interrupted.get() {
                            break;
                        }
                    }
                    let mut bridge = Bridge::new(&ctx, realm, self.limits, end)?;
                    let taken: Array = later.get::<_, Function>("take")?.call(())?;
                    taken
                        .iter::<Array>()
                        .map(|entry| {
                            let entry = entry?;
                            let request = entry.get::<f64>(0)? as u64;
                            let Some(shape) = self.open.get(&request).copied() else { return Ok(None) };
                            let result = if entry.get::<bool>(1)? {
                                bridge.output(entry.get(2)?, shape).map_err(|error| failed(&ctx, realm, error))
                            } else {
                                Err(JsHostError::Execution("JavaScript threw an exception".into()))
                            };
                            Ok(Some(JsSettled { request, result }))
                        })
                        .filter_map(rquickjs::Result::transpose)
                        .collect::<rquickjs::Result<Vec<_>>>()
                };
                let settled = run().map_err(|error| failed(&ctx, realm, error));
                if realm.interrupted.get() { Err(JsHostError::Timeout) } else { settled }
            })
        })
    }

    /// Drops the script's timers and what it still owes.
    fn stop(&self) {
        let (Ok(realm), Ok(end)) = (self.realm(), end_time(self.limits)) else { return };
        let Some(later) = &realm.later else { return };
        realm.with_invocation_deadline(end, || {
            realm.context.with(|ctx| {
                let stop = || later.clone().restore(&ctx)?.get::<_, Function>("stop")?.call::<_, ()>(());
                if let Err(Error::Exception) = stop() {
                    ctx.catch();
                }
            })
        });
    }

    fn realm(&self) -> Result<&Realm, JsHostError> {
        self.realm
            .as_ref()
            .ok_or_else(|| JsHostError::Registration("load the script first".into()))
    }
}

impl JsEngine for QuickJs {
    fn load_module(&mut self, id: &str, source: &str) -> Result<(), JsHostError> {
        if self.realm.is_some() {
            return Err(JsHostError::Registration(
                "one script per add-in runtime".into(),
            ));
        }
        if self.limits.heap_bytes == 0 || source.len() > self.limits.heap_bytes {
            return Err(JsHostError::Registration(
                "script exceeds the JavaScript heap limit".into(),
            ));
        }
        let end = end_time(self.limits)?;
        let runtime = Runtime::new().map_err(registration_error)?;
        runtime.set_memory_limit(self.limits.heap_bytes);
        let deadline = Rc::new(Cell::new(None));
        let interrupted = Rc::new(Cell::new(false));
        let interrupt_deadline = Rc::clone(&deadline);
        let interrupt_flag = Rc::clone(&interrupted);
        runtime.set_interrupt_handler(Some(Box::new(move || {
            if interrupt_deadline
                .get()
                .is_some_and(|end| Instant::now() >= end)
            {
                interrupt_flag.set(true);
                true
            } else {
                false
            }
        })));
        let context = Context::full(&runtime).map_err(registration_error)?;
        let result = context.with(|ctx| {
            let helpers: Object = ctx.eval(OFFICE_API)?;
            let later = if self.waits {
                let make: Function = ctx.eval(LATER)?;
                let made: Object = make.call((helpers.get::<_, Function>("errorCode")?,))?;
                Some(Persistent::save(&ctx, made))
            } else {
                None
            };
            {
                let _clear = ClearDeadline::arm(&deadline, end);
                if id.ends_with(".mjs") {
                    let loaded = Module::evaluate(ctx.clone(), id, source)?;
                    match loaded.result::<()>() {
                        Some(result) => result?,
                        None => {
                            return Ok(Err(JsHostError::Deferred {
                                reason: "asynchronous JavaScript module initialization",
                                owner: "dc-26wtr.6",
                            }));
                        }
                    }
                } else {
                    let mut options = EvalOptions::default();
                    options.strict = false;
                    options.filename = Some(id.to_owned());
                    ctx.eval_with_options::<(), _>(source, options)?;
                }
            }
            helpers.get::<_, Function>("seal")?.call::<_, ()>(())?;
            Ok(Ok((Persistent::save(&ctx, helpers), later)))
        });
        let (helpers, later) = match result {
            Ok(Ok(made)) => made,
            Ok(Err(error)) => return Err(error),
            Err(error) => {
                if interrupted.get() {
                    return Err(JsHostError::Timeout);
                }
                return Err(registration_error(error));
            }
        };
        self.realm = Some(Realm {
            helpers,
            later,
            context,
            _runtime: runtime,
            deadline,
            interrupted,
        });
        Ok(())
    }

    fn register_functions(&mut self, metadata: &FunctionsMetadata) -> Result<(), JsHostError> {
        let realm = self.realm()?;
        realm.context.with(|ctx| {
            let helpers = realm
                .helpers
                .clone()
                .restore(&ctx)
                .map_err(registration_error)?;
            let has: Function = helpers.get("has").map_err(registration_error)?;
            for spec in &metadata.functions {
                if !has
                    .call::<_, bool>((spec.id.to_ascii_uppercase(),))
                    .map_err(registration_error)?
                {
                    return Err(JsHostError::Registration(format!(
                        "{} has no CustomFunctions.associate entry",
                        spec.id
                    )));
                }
            }
            Ok(())
        })
    }

    fn invoke_sync(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
    ) -> Result<CalcValue, JsHostError> {
        match self.run(spec, arguments, invocation, None)? {
            JsStart::Value(value) => Ok(value),
            JsStart::Pending => unreachable!("only a named request waits"),
        }
    }

    fn waits_for_promises(&self) -> bool {
        self.waits
    }

    fn invoke_async(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
        request: u64,
    ) -> Result<JsStart, JsHostError> {
        let request = self.waits.then_some(request);
        let started = self.run(spec, arguments, invocation, request)?;
        if let (JsStart::Pending, Some(request)) = (&started, request) {
            self.open.insert(request, spec.result.dimensionality);
            if spec.options.stream {
                self.streams.insert(request);
            }
        }
        Ok(started)
    }

    fn take_settled(&mut self) -> Vec<JsSettled> {
        let settled = self.turn().unwrap_or_else(|why| {
            // The script ran too long, and which of its calls it was is not known: none of them answers.
            let why = why.to_string();
            self.stop();
            self.streams.clear();
            self.open.keys().map(|&request| JsSettled { request, result: Err(JsHostError::Execution(why.clone())) }).collect()
        });
        for JsSettled { request, .. } in &settled {
            if !self.streams.contains(request) {
                self.open.remove(request);
            }
        }
        settled
    }

    fn cancel(&mut self, request: u64) {
        self.streams.remove(&request);
        if self.open.remove(&request).is_none() {
            return;
        }
        let Ok(realm) = self.realm() else { return };
        let (Some(later), Ok(end)) = (&realm.later, end_time(self.limits)) else { return };
        realm.with_invocation_deadline(end, || {
            realm.context.with(|ctx| {
                let cancel = || later.clone().restore(&ctx)?.get::<_, Function>("cancel")?.call::<_, ()>((request as f64,));
                if let Err(Error::Exception) = cancel() {
                    // The add-in's own fault, with nobody to tell.
                    ctx.catch();
                }
            })
        });
    }
}

/// What the host says of an error that running guest code gave.
fn failed(ctx: &Ctx<'_>, realm: &Realm, error: Error) -> JsHostError {
    if matches!(error, Error::Exception) {
        ctx.catch();
    }
    if realm.interrupted.get() { JsHostError::Timeout } else { JsHostError::Execution(error.to_string()) }
}

fn end_time(limits: ExecLimits) -> Result<Instant, JsHostError> {
    Instant::now()
        .checked_add(limits.time)
        .ok_or(JsHostError::Timeout)
}

fn registration_error(error: Error) -> JsHostError {
    JsHostError::Registration(error.to_string())
}

struct Bridge<'a, 'js> {
    ctx: &'a Ctx<'js>,
    helpers: Object<'js>,
    later: Option<Object<'js>>,
    end: Instant,
    deadline: &'a Cell<Option<Instant>>,
    interrupted: &'a Cell<bool>,
    output_bytes: usize,
}

impl<'a, 'js> Bridge<'a, 'js> {
    fn new(ctx: &'a Ctx<'js>, realm: &'a Realm, limits: ExecLimits, end: Instant) -> rquickjs::Result<Self> {
        Ok(Self {
            helpers: realm.helpers.clone().restore(ctx)?,
            later: realm.later.clone().map(|later| later.restore(ctx)).transpose()?,
            ctx,
            end,
            deadline: &realm.deadline,
            interrupted: &realm.interrupted,
            output_bytes: limits.heap_bytes,
        })
    }

    fn without_deadline<T>(&self, run: impl FnOnce() -> T) -> T {
        struct Restore<'a>(&'a Cell<Option<Instant>>, Option<Instant>);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
            }
        }
        let saved = self.deadline.replace(None);
        let _restore = Restore(self.deadline, saved);
        run()
    }

    fn invoke(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
        request: Option<u64>,
    ) -> rquickjs::Result<Result<JsStart, JsHostError>> {
        let lookup: Function = self.helpers.get("lookup")?;
        let function: Function = lookup.call((spec.id.to_ascii_uppercase(),))?;
        let mut args = Args::new(self.ctx.clone(), arguments.len() + 1);
        for arg in arguments {
            let value = match arg {
                JsArgument::Value(value) => self.input(value, true)?,
                JsArgument::Repeating(values) => {
                    let array = Array::new(self.ctx.clone())?;
                    for (i, value) in values.iter().enumerate() {
                        define_element(&array, i, self.input(value, true)?)?;
                    }
                    array.into_value()
                }
            };
            args.push_arg(value)?;
        }
        let info = self.invocation(invocation)?;
        let later = self.later.clone().zip(request.map(|request| request as f64));
        let stream = later.clone().filter(|_| spec.options.stream);
        if let Some((later, request)) = &stream {
            later.get::<_, Function>("stream")?.call::<_, ()>((*request, info.clone()))?;
        }
        args.push_arg(info.clone())?;
        let called = function.call_arg(args);
        let value: Value = match called {
            Err(Error::Exception) => {
                let thrown = self.ctx.catch();
                if self.interrupted.get() {
                    return Ok(Err(JsHostError::Timeout));
                }
                if let Some((later, request)) = &stream {
                    later.get::<_, Function>("fail")?.call::<_, ()>((*request, thrown))?;
                    return Ok(Ok(JsStart::Pending));
                }
                return Ok(match self.returned_error(&thrown)? {
                    Some(code) => Ok(JsStart::Value(CalcValue::error(code))),
                    None => Err(JsHostError::Execution(
                        "JavaScript threw an exception".into(),
                    )),
                });
            }
            Err(error) => {
                if self.interrupted.get() {
                    return Ok(Err(JsHostError::Timeout));
                }
                return Err(error);
            }
            Ok(value) => value,
        };
        if stream.is_some() {
            return Ok(Ok(JsStart::Pending));
        }
        if value.is_promise() {
            if let Some((later, request)) = later {
                later.get::<_, Function>("wait")?.call::<_, ()>((request, info, value))?;
                return Ok(Ok(JsStart::Pending));
            }
            return Ok(Err(JsHostError::Deferred {
                reason: "JavaScript custom functions that return a Promise",
                owner: "dc-26wtr.6",
            }));
        }
        Ok(Ok(JsStart::Value(self.output(value, spec.result.dimensionality)?)))
    }

    fn invocation(&self, data: &JsInvocation) -> rquickjs::Result<Object<'js>> {
        let invocation = Object::new_proto(self.ctx.clone(), None)?;
        invocation.set("functionName", data.function_name.as_str())?;
        invocation.set("isInValuePreview", false)?;
        if let Some(address) = &data.address {
            invocation.set("address", address.as_str())?;
        }
        if let Some(addresses) = &data.parameter_addresses {
            let array = Array::new(self.ctx.clone())?;
            for (index, address) in addresses.iter().enumerate() {
                define_element(&array, index, address.as_deref())?;
            }
            invocation.set("parameterAddresses", array)?;
        }
        Ok(invocation)
    }

    fn input(&self, value: &CalcValue, may_be_matrix: bool) -> rquickjs::Result<Value<'js>> {
        if Instant::now() >= self.end {
            self.interrupted.set(true);
            return Err(conversion("argument conversion exceeded the time limit"));
        }
        let ctx = self.ctx.clone();
        Ok(match value.core_ref() {
            CoreRef::Number(n) => Value::new_float(ctx, n),
            CoreRef::Logical(b) => Value::new_bool(ctx, b),
            CoreRef::Empty | CoreRef::Missing => Value::new_null(ctx),
            CoreRef::Text(text) => {
                let from_units: Function = self.helpers.get("fromUnits")?;
                from_units.call((TypedArray::<u16>::new_copy(ctx, text.utf16_code_units())?,))?
            }
            CoreRef::Error(code) => {
                let make_error: Function = self.helpers.get("makeError")?;
                make_error.call((code.excel_spelling(),))?
            }
            CoreRef::Array(array) if may_be_matrix => {
                let outer = Array::new(ctx.clone())?;
                for i in 0..array.shape().rows {
                    let row = array.row_slice(i).expect("row in bounds");
                    let inner = Array::new(ctx.clone())?;
                    for (j, cell) in row.iter().enumerate() {
                        define_element(&inner, j, self.input(cell, false)?)?;
                    }
                    define_element(&outer, i, inner)?;
                }
                outer.into_value()
            }
            _ => return Err(conversion("expected a scalar worksheet value")),
        })
    }

    fn output(&mut self, value: Value<'js>, shape: Dimensionality) -> rquickjs::Result<CalcValue> {
        if value.is_array() && shape == Dimensionality::Matrix {
            return self.matrix(value.into_array().expect("checked array"));
        }
        self.scalar(value)
    }

    fn matrix(&mut self, array: Array<'js>) -> rquickjs::Result<CalcValue> {
        // Array::len assumes a small integer. A sparse result may declare a much larger length.
        let rows: u32 = array.as_object().get("length")?;
        if rows == 0 {
            return Ok(CalcValue::error(W::Calc));
        }
        if rows > MAX_ROWS {
            return Err(conversion("matrix exceeds Excel's row limit"));
        }
        let mut cells = Vec::new();
        let mut cols = 0;
        for i in 0..rows {
            let row: Array = array.get(i as usize)?;
            let width: u32 = row.as_object().get("length")?;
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
                cells.push(self.scalar(row.get(j as usize)?)?);
            }
        }
        let shape = ArrayShape {
            rows: rows as usize,
            cols: cols as usize,
        };
        CalcArray::new(shape, cells)
            .map(CalcValue::array)
            .ok_or_else(|| conversion("invalid matrix"))
    }

    fn scalar(&mut self, value: Value<'js>) -> rquickjs::Result<CalcValue> {
        self.charge(size_of::<CalcValue>())?;
        if let Some(n) = value.as_number() {
            return Ok(if n.is_finite() {
                CalcValue::number(n)
            } else {
                CalcValue::error(W::Num)
            });
        }
        if let Some(logical) = value.as_bool() {
            return Ok(CalcValue::logical(logical));
        }
        if value.is_string() {
            let to_units: Function = self.helpers.get("toUnits")?;
            let units: TypedArray<u16> =
                self.without_deadline(|| to_units.call((value, EXCEL_TEXT_MAX_UTF16_CODE_UNITS)))?;
            let units: &[u16] = units.as_ref();
            self.charge(std::mem::size_of_val(units))?;
            return Ok(CalcValue::text(ExcelText::from_utf16_code_units(
                units.to_vec(),
            )));
        }
        if value.is_null() || value.is_undefined() {
            return Ok(CalcValue::empty());
        }
        if let Some(code) = self.returned_error(&value)? {
            return Ok(CalcValue::error(code));
        }
        Err(conversion("expected a scalar worksheet result"))
    }

    fn returned_error(&self, value: &Value<'js>) -> rquickjs::Result<Option<W>> {
        let error_code: Function = self.helpers.get("errorCode")?;
        let code: Value = self.without_deadline(|| error_code.call((value.clone(),)))?;
        let Some(code) = code.as_string() else {
            return Ok(None);
        };
        Ok(match code.to_string()?.as_str() {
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

    fn charge(&mut self, bytes: usize) -> rquickjs::Result<()> {
        self.output_bytes = self
            .output_bytes
            .checked_sub(bytes)
            .ok_or_else(|| conversion("result exceeds the custom function memory limit"))?;
        Ok(())
    }
}

// Define ordinary elements directly so a guest's Array.prototype setters cannot
// intercept host argument construction.
fn define_element<'js>(
    array: &Array<'js>,
    index: usize,
    value: impl IntoJs<'js>,
) -> rquickjs::Result<()> {
    array.as_object().prop(
        index as u32,
        Property::from(value).configurable().enumerable().writable(),
    )
}

fn conversion(message: &'static str) -> Error {
    Error::new_from_js_message("JavaScript", "worksheet value", message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FunctionOptions, FunctionResult};
    use std::time::Duration;

    fn spec(id: &str, dimensionality: Dimensionality) -> FunctionSpec {
        FunctionSpec {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            help_url: None,
            parameters: Vec::new(),
            result: FunctionResult {
                description: String::new(),
                dimensionality,
            },
            options: FunctionOptions::default(),
        }
    }

    /// Native-only: QuickJS runs in a native runtime.
    #[test]
    fn completed_invoke_sync_results_survive_an_elapsed_deadline() {
        let mut engine = QuickJs::new(ExecLimits::default());
        engine
            .load_module(
                "probe",
                r#"
                CustomFunctions.associate('NUM', () => 42);
                CustomFunctions.associate('TEXT', () => 'hello');
                CustomFunctions.associate('MATRIX', () => [[1, 'two'], [true, null]]);
                CustomFunctions.associate('ERR_RET', () => new CustomFunctions.Error(CustomFunctions.ErrorCode.divisionByZero));
                CustomFunctions.associate('ERR_THROW', () => { throw new CustomFunctions.Error(CustomFunctions.ErrorCode.invalidName); });
                CustomFunctions.associate('BAD', () => ({}));
                CustomFunctions.associate('SPIN', () => { for (;;) {} });
                CustomFunctions.associate('GETTER_SPIN', () => {
                    const a = [[]];
                    Object.defineProperty(a, 0, { get() { for (;;) {} } });
                    return a;
                });
                "#,
            )
            .unwrap();

        let invocation = JsInvocation {
            function_name: "Probe.TEST".into(),
            ..Default::default()
        };

        // Force Instant::now() >= end before Bridge::invoke finishes, matching the race where
        // the clock ticks past end as a completed JS call returns.
        engine.limits.time = Duration::ZERO;

        assert_eq!(
            engine.invoke_sync(&spec("NUM", Dimensionality::Scalar), &[], &invocation),
            Ok(CalcValue::number(42.)),
        );
        assert_eq!(
            engine.invoke_sync(&spec("TEXT", Dimensionality::Scalar), &[], &invocation),
            Ok(CalcValue::text(ExcelText::from_interop_assignment("hello"))),
        );
        assert_eq!(
            engine.invoke_sync(&spec("MATRIX", Dimensionality::Matrix), &[], &invocation),
            Ok(CalcValue::array(
                CalcArray::new(
                    ArrayShape { rows: 2, cols: 2 },
                    vec![
                        CalcValue::number(1.),
                        CalcValue::text(ExcelText::from_interop_assignment("two")),
                        CalcValue::logical(true),
                        CalcValue::empty(),
                    ],
                )
                .unwrap()
            )),
        );
        assert_eq!(
            engine.invoke_sync(&spec("ERR_RET", Dimensionality::Scalar), &[], &invocation),
            Ok(CalcValue::error(W::Div0)),
        );
        assert_eq!(
            engine.invoke_sync(&spec("ERR_THROW", Dimensionality::Scalar), &[], &invocation),
            Ok(CalcValue::error(W::Name)),
        );
        assert!(matches!(
            engine.invoke_sync(&spec("BAD", Dimensionality::Scalar), &[], &invocation),
            Err(JsHostError::Execution(_)),
        ));
        assert_eq!(engine.realm().unwrap().deadline.get(), None);

        // Truly non-terminating guest execution and matrix getters must still time out.
        engine.limits.time = Duration::from_millis(50);
        assert_eq!(
            engine.invoke_sync(&spec("SPIN", Dimensionality::Scalar), &[], &invocation),
            Err(JsHostError::Timeout),
        );
        assert_eq!(
            engine.invoke_sync(&spec("GETTER_SPIN", Dimensionality::Matrix), &[], &invocation),
            Err(JsHostError::Timeout),
        );
        assert_eq!(engine.realm().unwrap().deadline.get(), None);
    }

    /// Native-only: QuickJS runs in a native runtime.
    #[test]
    fn load_module_disarms_deadline_before_sealing_and_times_out_spinning_init() {
        let mut engine = QuickJs::new(ExecLimits {
            time: Duration::ZERO,
            ..ExecLimits::default()
        });
        engine
            .load_module(
                "zero-deadline",
                r#"
                CustomFunctions.associate('OK', () => 7);
                CustomFunctions.associate('LATE_ASSOC', () => {
                    CustomFunctions.associate('AFTER', () => 1);
                    return 0;
                });
                "#,
            )
            .unwrap();
        assert_eq!(engine.realm().unwrap().deadline.get(), None);

        engine.limits.time = Duration::from_millis(50);
        let invocation = JsInvocation {
            function_name: "Probe.TEST".into(),
            ..Default::default()
        };
        assert_eq!(
            engine.invoke_sync(&spec("OK", Dimensionality::Scalar), &[], &invocation),
            Ok(CalcValue::number(7.)),
        );
        assert!(matches!(
            engine.invoke_sync(
                &spec("LATE_ASSOC", Dimensionality::Scalar),
                &[],
                &invocation,
            ),
            Err(JsHostError::Execution(_)),
        ));

        let mut spinner = QuickJs::new(ExecLimits {
            time: Duration::from_millis(50),
            ..ExecLimits::default()
        });
        assert_eq!(
            spinner.load_module("spin", "for (;;) {}"),
            Err(JsHostError::Timeout),
        );
    }

    /// Wait for `count` results of `engine`, as its program does.
    fn settle(engine: &mut QuickJs, count: usize) -> Vec<JsSettled> {
        let end = Instant::now() + Duration::from_secs(5);
        let mut settled = Vec::new();
        while settled.len() < count && Instant::now() < end {
            settled.extend(engine.take_settled());
            std::thread::sleep(Duration::from_millis(1));
        }
        settled
    }

    /// Native-only: QuickJS runs in a native runtime.
    #[test]
    fn promises_settle_when_the_program_asks() {
        let mut engine = QuickJs::new(ExecLimits { time: Duration::from_millis(300), ..Default::default() }).waiting_for_promises();
        engine
            .load_module(
                "later",
                r#"
                console.log('loaded');
                const after = (ms, value) => new Promise(done => setTimeout(done, ms, value));
                CustomFunctions.associate('NOW', () => 1);
                CustomFunctions.associate('SOON', async () => [[await after(5, 2), await after(5, 'x')]]);
                CustomFunctions.associate('BAD', async () => { await after(1); throw new Error('no'); });
                CustomFunctions.associate('NA', async () => { throw new CustomFunctions.Error(CustomFunctions.ErrorCode.notAvailable); });
                CustomFunctions.associate('SPIN', async () => { await after(1); for (;;) {} });
                "#,
            )
            .unwrap();
        let invocation = JsInvocation::default();
        let start = |engine: &mut QuickJs, id: &str, request| {
            engine.invoke_async(&spec(id, Dimensionality::Matrix), &[], &invocation, request).unwrap()
        };
        assert!(engine.waits_for_promises() && engine.take_settled().is_empty());
        assert_eq!(start(&mut engine, "NOW", 1), JsStart::Value(CalcValue::number(1.)));
        for (id, request) in [("SOON", 2), ("BAD", 3), ("NA", 4), ("SOON", 5)] {
            assert_eq!(start(&mut engine, id, request), JsStart::Pending);
        }
        engine.cancel(5);
        let mut settled = settle(&mut engine, 3);
        settled.sort_by_key(|settled| settled.request);
        let row = [CalcValue::number(2.), CalcValue::text(ExcelText::from_interop_assignment("x"))];
        let row = CalcValue::array(CalcArray::new(ArrayShape { rows: 1, cols: 2 }, row.to_vec()).unwrap());
        assert_eq!(settled[0], JsSettled { request: 2, result: Ok(row) });
        assert!(settled[1].request == 3 && settled[1].result.is_err());
        assert_eq!(settled[2], JsSettled { request: 4, result: Ok(CalcValue::error(W::NA)) });
        std::thread::sleep(Duration::from_millis(20));
        assert!(engine.take_settled().is_empty() && engine.open.is_empty(), "each settles once, and a cancelled one never");

        // A job that never ends ends what waits, and the engine goes on.
        start(&mut engine, "SPIN", 6);
        let stopped = settle(&mut engine, 1);
        assert!(stopped[0].request == 6 && stopped[0].result.is_err(), "{stopped:?}");
        assert_eq!(start(&mut engine, "NOW", 7), JsStart::Value(CalcValue::number(1.)));
    }

    /// Native-only: QuickJS runs in a native runtime.
    #[test]
    fn a_streaming_function_gives_values_until_it_is_cancelled() {
        let mut engine = QuickJs::new(ExecLimits::default()).waiting_for_promises();
        engine
            .load_module(
                "live",
                r#"
                let ended = 0;
                CustomFunctions.associate('TICKS', info => {
                    let count = 0;
                    const timer = setInterval(() => { info.setResult(++count); info.setResult(count * 10); }, 2);
                    info.onCanceled = () => { ended++; clearInterval(timer); };
                });
                CustomFunctions.associate('ENDED', () => ended);
                CustomFunctions.associate('THROWS', () => { throw new CustomFunctions.Error(CustomFunctions.ErrorCode.notAvailable); });
                "#,
            )
            .unwrap();
        let mut ticks = spec("TICKS", Dimensionality::Scalar);
        ticks.options.stream = true;
        let mut throws = spec("THROWS", Dimensionality::Scalar);
        throws.options.stream = true;
        let invocation = JsInvocation::default();
        assert_eq!(engine.invoke_async(&ticks, &[], &invocation, 1), Ok(JsStart::Pending));
        let values: Vec<_> = settle(&mut engine, 3).into_iter().map(|settled| (settled.request, settled.result)).collect();
        // On a slow machine the timer runs more than once before the program asks.
        let tens: Vec<_> = (1..=1000).map(|count| (1, Ok(CalcValue::number(f64::from(count) * 10.)))).filter(|ten| values.contains(ten)).collect();
        assert!(values.len() == 3 && values == tens, "the last of each turn: {values:?}");
        engine.cancel(1);
        std::thread::sleep(Duration::from_millis(10));
        assert!(engine.take_settled().is_empty());
        assert_eq!(engine.invoke_sync(&spec("ENDED", Dimensionality::Scalar), &[], &invocation), Ok(CalcValue::number(1.)));
        assert_eq!(engine.invoke_async(&throws, &[], &invocation, 2), Ok(JsStart::Pending));
        assert_eq!(settle(&mut engine, 1), [JsSettled { request: 2, result: Ok(CalcValue::error(W::NA)) }]);
    }
}

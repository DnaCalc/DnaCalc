//! The browser backend (`engine-browser`, dc-yx5hx): one dedicated sub-Worker per add-in.
//!
//! `JsEngine` is synchronous, so the calling thread blocks in `Atomics.wait` on a shared buffer
//! until the Worker replies; that is legal only inside a dedicated worker, and the shared buffer
//! needs a cross-origin-isolated page. When the wall deadline passes the Worker is terminated, so
//! a runaway loop cannot hold the thread. A terminated add-in loses its state: the next call starts
//! a fresh Worker and runs the source again. Requests are posted messages; replies are bytes in the
//! shared buffer (the layout is in `browser_worker.js`).
//!
//! A browser cannot start a Worker while the thread that asked for it is blocked, so Workers are
//! started ahead of time with [`BrowserWorker::warm`] (an `await` while the host is idle) and taken
//! by [`BrowserWorker::new`]. Each engine holds a running Worker and a standby; a terminated Worker
//! is replaced by the standby, and a new standby starts and is ready once the host next yields.
//!
//! Not bounded here: the JavaScript heap (a browser gives a Worker no ceiling; `ExecLimits::heap_bytes`
//! bounds the script size and the decoded result only) and guest network access (`fetch` and the other
//! globals are removed, but a dynamic `import()` of a URL is not blocked).

use crate::office_api::OFFICE_API;
use crate::{ExecLimits, FunctionSpec, FunctionsMetadata, JsArgument, JsEngine, JsHostError, JsInvocation, JsSettled, JsStart, Dimensionality};
use calc_value::{
    ArrayShape, CalcArray, CalcValue, CoreRef, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText, MAX_COLUMNS,
    MAX_ROWS, WorksheetErrorCode as W,
};
use js_sys::{Array, Atomics, Date, Int32Array, Object, Reflect, SharedArrayBuffer, Uint8Array};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Blob, BlobPropertyBag, MessageEvent, Url, Worker};

/// The worker script, embedded as bytes: `include_bytes!` reads data and the architecture scan allows it.
const WORKER_SOURCE: &str = match core::str::from_utf8(include_bytes!("browser_worker.js")) {
    Ok(text) => text,
    Err(_) => panic!("browser_worker.js is not UTF-8"),
};
/// Bytes in the shared reply buffer, header included: the largest result a call can return.
const BUFFER_BYTES: u32 = 16 << 20;
pub(crate) const HEADER: u32 = 16;

pub struct BrowserWorker {
    limits: ExecLimits,
    /// The module id and source, kept to run again on the standby after a terminated Worker.
    loaded: Option<(String, String)>,
    live: Option<Live>,
    standby: Option<Live>,
    /// The calls whose Promise the live Worker has not settled.
    waiting: BTreeMap<u64, bool>,
    /// The calls that ended with their Worker.
    lost: Vec<u64>,
}

thread_local! {
    /// Workers that have started and answered `init`.
    static POOL: std::cell::RefCell<Vec<Live>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Where the page serves `browser_worker.js`. Without it, Workers start from a blob of the embedded script.
    static SERVED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// What the program does when a Worker has sent a result that nobody was blocked for.
    static ON_SETTLED: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

/// What a Worker sent on its own: a request and its reply.
type Inbox = Rc<RefCell<Vec<(u64, Vec<u8>)>>>;

pub(crate) struct Live {
    pub(crate) worker: Worker,
    /// The blob the Worker started from, if it did.
    blob: Option<String>,
    pub(crate) flags: Int32Array,
    pub(crate) bytes: Uint8Array,
    listener: Option<(Inbox, Closure<dyn FnMut(MessageEvent)>)>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.terminate();
        if let Some(blob) = &self.blob {
            let _ = Url::revoke_object_url(blob);
        }
    }
}

impl std::fmt::Debug for BrowserWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrowserWorker").field("limits", &self.limits).field("loaded", &self.loaded.is_some()).finish()
    }
}

impl BrowserWorker {
    /// Start Workers from the page's own copy of `browser_worker.js`. A page whose content policy admits no
    /// blob Workers needs it, and the file's response can then carry a policy for add-ins alone: running a
    /// script takes `'unsafe-eval'`, and `default-src 'none'` closes the network, `import()` included.
    pub fn serve_from(url: String) {
        SERVED.set(Some(url));
    }

    /// Start Workers until at least `count` are waiting for [`BrowserWorker::new`]. Await this while
    /// the thread is free to run its event loop; each engine takes two.
    pub async fn warm(count: usize) -> Result<(), JsHostError> {
        while POOL.with(|pool| pool.borrow().len()) < count {
            let live = Live::boot().await?;
            POOL.with(|pool| pool.borrow_mut().push(live));
        }
        Ok(())
    }

    /// An engine over a started Worker and a standby; see [`BrowserWorker::warm`].
    pub async fn start(limits: ExecLimits) -> Result<Self, JsHostError> {
        Self::warm(2).await?;
        Ok(Self::new(limits))
    }

    /// An unloaded backend that takes its Workers from the warmed pool. Without one, loading fails.
    pub fn new(limits: ExecLimits) -> Self {
        Self { limits, loaded: None, live: Live::take(), standby: Live::take(), waiting: BTreeMap::new(), lost: Vec::new() }
    }

    /// Call `then` each time a Promise has settled or was lost with its Worker, also in the middle of another
    /// call: `then` only makes sure that [`JsEngine::take_settled`] is asked soon.
    pub fn on_settled(then: impl Fn() + 'static) {
        ON_SETTLED.set(Some(Rc::new(then)));
    }
}

pub(crate) fn registration(message: impl Into<String>) -> JsHostError {
    JsHostError::Registration(message.into())
}

/// Tell the program that a call which nobody was blocked for has ended.
pub(crate) fn settled() {
    if let Some(then) = ON_SETTLED.with_borrow(Clone::clone) {
        then();
    }
}

pub(crate) fn js_text(value: JsValue) -> String {
    value.as_string().or_else(|| js_sys::JSON::stringify(&value).ok().and_then(|s| s.as_string())).unwrap_or_else(|| "JavaScript threw".into())
}

pub(crate) fn set(object: &Object, name: &str, value: impl Into<JsValue>) {
    let _ = Reflect::set(object, &JsValue::from_str(name), &value.into());
}


impl Live {
    /// A started Worker from the warmed pool.
    pub(crate) fn take() -> Option<Live> {
        POOL.with(|pool| pool.borrow_mut().pop())
    }

    /// Create the Worker and post `init`; it answers once it has started.
    fn spawn() -> Result<Live, JsHostError> {
        let served = SERVED.with_borrow(Clone::clone);
        let blob = match served {
            Some(_) => None,
            None => Some(Self::blob_url().map_err(|e| registration(js_text(e)))?),
        };
        let url = served.as_ref().or(blob.as_ref()).expect("one of them is set");
        let worker = Worker::new(url).map_err(|e| registration(js_text(e)))?;
        let sab = SharedArrayBuffer::new(BUFFER_BYTES);
        let live = Live { worker, blob, flags: Int32Array::new(&sab), bytes: Uint8Array::new(&sab), listener: None };
        let init = Object::new();
        set(&init, "op", "init");
        set(&init, "api", OFFICE_API);
        set(&init, "sab", sab);
        live.worker.post_message(&init).map_err(|e| registration(js_text(e)))?;
        Ok(live)
    }

    fn blob_url() -> Result<String, JsValue> {
        let parts = Array::of1(&JsValue::from_str(WORKER_SOURCE));
        let options = BlobPropertyBag::new();
        options.set_type("text/javascript");
        Url::create_object_url_with_blob(&Blob::new_with_str_sequence_and_options(&parts, &options)?)
    }

    /// Keep what the Worker sends on its own from now on.
    pub(crate) fn listen(&mut self) {
        let inbox = Inbox::default();
        let held = inbox.clone();
        let listener = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            // Its first message only says that it has started.
            let Ok(message) = event.data().dyn_into::<Array>() else { return };
            let (Some(request), Ok(bytes)) = (message.get(0).as_f64(), message.get(1).dyn_into::<Uint8Array>()) else { return };
            held.borrow_mut().push((request as u64, bytes.to_vec()));
            settled();
        });
        self.worker.set_onmessage(Some(listener.as_ref().unchecked_ref()));
        self.listener = Some((inbox, listener));
    }

    pub(crate) fn inbox(&self) -> Vec<(u64, Vec<u8>)> {
        self.listener.as_ref().map(|(inbox, _)| inbox.take()).unwrap_or_default()
    }

    /// Whether the Worker has answered `init`, without blocking.
    fn ready(&self) -> bool {
        Atomics::load(&self.flags, 0).map(|n| n >= 1).unwrap_or(false)
    }

    async fn boot() -> Result<Live, JsHostError> {
        let live = Self::spawn()?;
        let worker = live.worker.clone();
        let promise = js_sys::Promise::new(&mut |resolve, reject| {
            worker.set_onmessage(Some(&resolve));
            worker.set_onerror(Some(&reject));
        });
        wasm_bindgen_futures::JsFuture::from(promise)
            .await
            .map_err(|e| registration(format!("the browser Worker did not start: {}", js_text(e))))?;
        live.worker.set_onmessage(None);
        live.worker.set_onerror(None);
        Ok(live)
    }

    /// Post a request and block until the Worker replies or `timeout_ms` passes.
    fn exchange(&self, message: &Object, timeout_ms: f64) -> Result<Vec<u8>, JsHostError> {
        let before = self.replies()?;
        self.worker.post_message(message).map_err(|e| registration(js_text(e)))?;
        self.reply_after(before, Date::now() + timeout_ms)
    }

    pub(crate) fn replies(&self) -> Result<i32, JsHostError> {
        Atomics::load(&self.flags, 0).map_err(|e| registration(js_text(e)))
    }

    /// Block until there is a reply after the first `before` ones, or the clock passes `end`.
    pub(crate) fn reply_after(&self, before: i32, end: f64) -> Result<Vec<u8>, JsHostError> {
        loop {
            let remaining = end - Date::now();
            if remaining <= 0.0 {
                return Err(JsHostError::Timeout);
            }
            let outcome = Atomics::wait_with_timeout(&self.flags, 0, before, remaining).map_err(|e| {
                JsHostError::Execution(format!("the browser backend must run in a dedicated worker: {}", js_text(e)))
            })?;
            if outcome.as_string().as_deref() == Some("timed-out") {
                return Err(JsHostError::Timeout);
            }
            if self.replies()? != before {
                break;
            }
        }
        let length = Atomics::load(&self.flags, 1).map_err(|e| registration(js_text(e)))? as u32;
        let end = HEADER.checked_add(length).filter(|end| *end <= self.bytes.length());
        let end = end.ok_or_else(|| JsHostError::Execution("the add-in's answer has no usable length".into()))?;
        Ok(self.bytes.subarray(HEADER, end).to_vec())
    }
}

// ---- wire values ------------------------------------------------------------------------------

fn put_text(out: &mut Vec<u8>, units: &[u16]) {
    out.extend_from_slice(&(units.len() as u32).to_le_bytes());
    for unit in units {
        out.extend_from_slice(&unit.to_le_bytes());
    }
}

fn put_value(out: &mut Vec<u8>, value: &CalcValue, may_be_matrix: bool) -> Result<(), JsHostError> {
    match value.core_ref() {
        CoreRef::Number(n) => {
            out.push(0);
            out.extend_from_slice(&n.to_le_bytes());
        }
        CoreRef::Logical(b) => out.extend_from_slice(&[1, u8::from(b)]),
        CoreRef::Empty | CoreRef::Missing => out.push(2),
        CoreRef::Text(text) => {
            out.push(3);
            put_text(out, text.utf16_code_units());
        }
        CoreRef::Error(code) => {
            out.push(4);
            put_text(out, &code.excel_spelling().encode_utf16().collect::<Vec<_>>());
        }
        CoreRef::Array(array) if may_be_matrix => {
            out.push(5);
            out.extend_from_slice(&(array.shape().rows as u32).to_le_bytes());
            out.extend_from_slice(&(array.shape().cols as u32).to_le_bytes());
            for i in 0..array.shape().rows {
                for cell in array.row_slice(i).expect("row in bounds") { // ubs:ignore - i < rows.
                    put_value(out, cell, false)?;
                }
            }
        }
        _ => return Err(conversion("expected a scalar worksheet value")),
    }
    Ok(())
}

fn conversion(message: &str) -> JsHostError {
    JsHostError::Execution(format!("JavaScript worksheet value: {message}"))
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    budget: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], JsHostError> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len()).ok_or_else(|| conversion("truncated reply"))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }
    fn u8(&mut self) -> Result<u8, JsHostError> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, JsHostError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("four bytes"))) // ubs:ignore - take(4).
    }
    fn units(&mut self) -> Result<Vec<u16>, JsHostError> {
        let n = self.u32()? as usize;
        if n > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
            return Err(conversion("custom function text exceeds Excel's cell limit"));
        }
        self.charge(n * 2)?;
        Ok(self.take(n * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
    }
    fn text(&mut self) -> Result<String, JsHostError> {
        Ok(String::from_utf16_lossy(&self.units()?))
    }
    fn charge(&mut self, bytes: usize) -> Result<(), JsHostError> {
        self.budget = self.budget.checked_sub(bytes).ok_or_else(|| conversion("result exceeds the custom function memory limit"))?;
        Ok(())
    }
    fn value(&mut self, scalar_only: bool) -> Result<CalcValue, JsHostError> {
        self.charge(size_of::<CalcValue>())?;
        Ok(match self.u8()? {
            0 => {
                let n = f64::from_le_bytes(self.take(8)?.try_into().expect("eight bytes")); // ubs:ignore - take(8).
                CalcValue::number(n)
            }
            1 => CalcValue::logical(self.u8()? != 0),
            2 => CalcValue::empty(),
            3 => CalcValue::text(ExcelText::from_utf16_code_units(self.units()?)),
            4 => CalcValue::error(match self.u8()? {
                0 => W::Null,
                1 => W::Div0,
                2 => W::Value,
                3 => W::Ref,
                4 => W::Name,
                5 => W::Num,
                6 => W::NA,
                7 => W::Calc,
                _ => return Err(conversion("unknown error code")),
            }),
            5 if !scalar_only => {
                let rows = self.u32()?;
                let cols = self.u32()?;
                if rows == 0 || rows > MAX_ROWS || cols == 0 || cols > MAX_COLUMNS {
                    return Err(conversion("invalid matrix shape"));
                }
                let mut cells = Vec::new();
                for _ in 0..(rows as usize * cols as usize) {
                    cells.push(self.value(true)?);
                }
                let shape = ArrayShape { rows: rows as usize, cols: cols as usize };
                CalcValue::array(CalcArray::new(shape, cells).ok_or_else(|| conversion("invalid matrix"))?)
            }
            _ => return Err(conversion("unknown wire value")),
        })
    }
}

/// The payload of a reply; kinds 1, 2 and 3 become the host error they stand for.
pub(crate) fn open(bytes: &[u8], budget: usize) -> Result<&[u8], JsHostError> {
    let mut reader = Reader { bytes, at: 0, budget: budget.max(1 << 16) };
    match reader.u8()? {
        0 => Ok(&bytes[1..]),
        1 => Err(JsHostError::Execution(reader.text()?)),
        2 => Err(JsHostError::Deferred { reason: "JavaScript custom functions that return a Promise", owner: "dc-26wtr.6" }),
        3 => Err(registration(reader.text()?)),
        _ => Err(conversion("unknown reply")),
    }
}

impl BrowserWorker {
    fn timeout_ms(&self) -> f64 {
        self.limits.time.as_secs_f64() * 1000.0
    }

    /// Post the module to `live`, which is already running, and wait for it to initialise.
    fn load_into(&self, live: &Live) -> Result<(), JsHostError> {
        let (id, source) = self.loaded.as_ref().ok_or_else(|| registration("load the script first"))?;
        let message = Object::new();
        set(&message, "op", "load");
        set(&message, "id", id.as_str());
        set(&message, "source", source.as_str());
        set(&message, "module", id.ends_with(".mjs"));
        let bytes = live.exchange(&message, self.timeout_ms())?;
        open(&bytes, 0)?;
        Ok(())
    }

    /// Replace a terminated Worker with the standby and queue a new standby.
    fn promote(&mut self) -> Result<(), JsHostError> {
        let Some(mut next) = self.standby.take().filter(Live::ready) else {
            self.standby = Live::spawn().ok();
            return Err(JsHostError::Execution(
                "the browser Worker was terminated at its deadline and its replacement has not started: yield to the event loop".into(),
            ));
        };
        self.standby = Live::spawn().ok();
        self.load_into(&next)?;
        next.listen();
        self.live = Some(next);
        Ok(())
    }
}

impl JsEngine for BrowserWorker {
    fn load_module(&mut self, id: &str, source: &str) -> Result<(), JsHostError> {
        if self.loaded.is_some() {
            return Err(registration("one script per add-in runtime"));
        }
        if self.limits.heap_bytes == 0 || source.len() > self.limits.heap_bytes {
            return Err(registration("script exceeds the JavaScript heap limit"));
        }
        let mut live = self.live.take().ok_or_else(|| {
            JsHostError::Execution("no started browser Worker: await BrowserWorker::warm before creating the engine".into())
        })?;
        self.loaded = Some((id.to_owned(), source.to_owned()));
        let result = self.load_into(&live);
        match result {
            Ok(()) => {
                live.listen();
                self.live = Some(live);
            }
            Err(_) => self.loaded = None,
        }
        result
    }

    fn register_functions(&mut self, metadata: &FunctionsMetadata) -> Result<(), JsHostError> {
        let live = self.live.as_ref().ok_or_else(|| registration("load the script first"))?;
        let ids = Array::new();
        for spec in &metadata.functions {
            ids.push(&JsValue::from_str(&spec.id.to_ascii_uppercase()));
        }
        let message = Object::new();
        set(&message, "op", "has");
        set(&message, "ids", ids);
        let bytes = live.exchange(&message, self.timeout_ms()).map_err(|e| match e {
            JsHostError::Timeout => registration("association lookup timed out"),
            other => other,
        })?;
        open(&bytes, 0).map(|_| ())
    }

    fn invoke_sync(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
    ) -> Result<CalcValue, JsHostError> {
        self.call(spec, arguments, invocation, None)
    }

    fn waits_for_promises(&self) -> bool {
        true
    }

    fn invoke_async(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
        request: u64,
    ) -> Result<JsStart, JsHostError> {
        match self.call(spec, arguments, invocation, Some(request)) {
            Err(JsHostError::Deferred { .. }) => {
                self.waiting.insert(request, spec.options.stream);
                Ok(JsStart::Pending)
            }
            done => done.map(JsStart::Value),
        }
    }

    fn take_settled(&mut self) -> Vec<JsSettled> {
        let lost = std::mem::take(&mut self.lost).into_iter().map(|request| JsSettled {
            request,
            result: Err(JsHostError::Execution("the add-in was stopped before the function answered".into())),
        });
        let inbox = self.live.as_ref().map(Live::inbox).unwrap_or_default();
        let settled = inbox.into_iter().filter(|(request, _)| match self.waiting.get(request) {
            Some(true) => true,
            Some(false) => self.waiting.remove(request).is_some(),
            None => false,
        });
        let settled = settled.map(|(request, bytes)| {
            JsSettled { request, result: self.limits.result(&bytes) }
        });
        lost.chain(settled).collect()
    }

    fn cancel(&mut self, request: u64) {
        if let (true, Some(live)) = (self.waiting.remove(&request).is_some(), &self.live) {
            let message = Object::new();
            set(&message, "op", "cancel");
            set(&message, "request", request as f64);
            let _ = live.worker.post_message(&message);
        }
    }
}

impl ExecLimits {
    /// The value in a reply.
    fn result(&self, bytes: &[u8]) -> Result<CalcValue, JsHostError> {
        Reader { bytes: open(bytes, self.heap_bytes)?, at: 0, budget: self.heap_bytes }.value(false)
    }
}

impl BrowserWorker {
    fn call(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
        request: Option<u64>,
    ) -> Result<CalcValue, JsHostError> {
        if self.live.is_none() {
            // The previous Worker was terminated at its deadline: run the source again on the standby.
            self.promote()?;
        }
        let mut args = Vec::new();
        args.extend_from_slice(&(arguments.len() as u32).to_le_bytes());
        for argument in arguments {
            match argument {
                JsArgument::Value(value) => {
                    args.push(0);
                    put_value(&mut args, value, true)?;
                }
                JsArgument::Repeating(values) => {
                    args.push(1);
                    args.extend_from_slice(&(values.len() as u32).to_le_bytes());
                    for value in values {
                        put_value(&mut args, value, true)?;
                    }
                }
            }
        }
        let mut info = serde_json::Map::new();
        info.insert("functionName".into(), invocation.function_name.clone().into());
        if let Some(address) = &invocation.address {
            info.insert("address".into(), address.clone().into());
        }
        if let Some(addresses) = &invocation.parameter_addresses {
            info.insert("parameterAddresses".into(), serde_json::to_value(addresses).map_err(|e| conversion(&e.to_string()))?);
        }
        let message = Object::new();
        set(&message, "op", "call");
        set(&message, "id", spec.id.to_ascii_uppercase());
        set(&message, "matrix", spec.result.dimensionality == Dimensionality::Matrix);
        set(&message, "args", Uint8Array::from(args.as_slice()));
        set(&message, "invocation", serde_json::Value::Object(info).to_string());
        if let Some(request) = request {
            set(&message, "request", request as f64);
            set(&message, "stream", spec.options.stream);
        }
        let timeout = self.timeout_ms();
        let live = self.live.as_ref().ok_or_else(|| registration("load the script first"))?;
        let bytes = match live.exchange(&message, timeout) {
            Err(JsHostError::Timeout) => {
                self.live = None;
                self.lost.extend(std::mem::take(&mut self.waiting).into_keys());
                if !self.lost.is_empty() {
                    settled();
                }
                return Err(JsHostError::Timeout);
            }
            other => other?,
        };
        self.limits.result(&bytes)
    }
}

//! Only owned values and request messages cross this boundary. The evaluator and its
//! borrowed reader remain on the main lane; native calls and their frees use one worker.
use crate::native::{Module, Registration, State, XllFunction};
use calc_xll_abi::{coerce, reading_here, reading_with};
use calc_func::UserFunctionContext;
use calc_value::{CalcValue, CellKey, ReferenceLike};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::Ordering,
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

type Job = Box<dyn FnOnce() + Send>;
pub(crate) struct Pool {
    sender: Option<Sender<Job>>,
    threads: Vec<JoinHandle<()>>,
}
impl Pool {
    pub fn capacity(&self) -> usize {
        self.threads.len()
    }
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        let count = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1)
            .clamp(1, 4);
        // A computer that gives no more threads calculates with fewer. With none, a call is refused.
        let threads = (0..count)
            .filter_map(|index| {
                let receiver = receiver.clone();
                std::thread::Builder::new()
                    .name(format!("xll-calculation-{index}"))
                    .spawn(move || {
                        // Once for the thread, not for each call.
                        let _screen = calc_xll_abi::AddinScreen::addin();
                        loop {
                            let job = receiver.lock().unwrap_or_else(std::sync::PoisonError::into_inner).recv();
                            match job {
                                Ok(job) => job(),
                                Err(_) => break,
                            }
                        }
                    })
                    .ok()
            })
            .collect();
        Self {
            sender: Some(sender),
            threads,
        }
    }
}
impl Drop for Pool {
    fn drop(&mut self) {
        self.sender.take();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}
type Reply = Sender<Result<CalcValue, String>>;
type ReadReply = Sender<Result<calc_func::ReferenceRead, String>>;
enum Request {
    /// A typed read: the owner answers `Pending` for a producer not yet calculated (status 64).
    /// `true` asks for the typed read; `false` for the plain value read, answered as `Value`.
    Read(ReferenceLike, bool, ReadReply),
    ArgumentRead(ReferenceLike, bool, ReadReply),
    Reevaluate(calc_func::UserReevaluationReason, Sender<Result<(), String>>),
    Worksheet(String, Vec<CalcValue>, &'static str, Reply),
    Refuse(&'static str, &'static str),
    Volatile(bool),
    CallerArea(Sender<Option<calc_value::GridArea>>),
    /// The call returned, after this long; `true` when it asked xlfRtd, which a calculation
    /// thread refuses.
    Done(Result<CalcValue, String>, Vec<String>, bool, Duration),
}

/// Whether a thread-safe function's calls are so short that the owner makes them itself, as Excel
/// makes some of them on its main thread. Handing one over costs two changes of thread, tens of
/// microseconds, so many cells with a short function took several times longer on the pool.
///
/// The calls are weighed together: each has [`ShortCalls::SHORT`] to spend, what it leaves is
/// saved, and a function with savings is called here. So a short function stays while the machine
/// interrupts it now and then, and one that is long every so often goes to the pool.
#[derive(Debug, Default)]
pub(crate) struct ShortCalls {
    /// Microseconds.
    saved: Cell<i64>,
    on_owner: Cell<bool>,
}
impl ShortCalls {
    /// About what handing a call over costs, in microseconds.
    const SHORT: i64 = 100;
    /// The savings that bring a function here: eight very short calls.
    const ENOUGH: i64 = 700;
    /// The most that is saved, so that one call this long always sends the function back.
    const MOST: i64 = 50_000;
    /// The most that is owed, some fifty short calls.
    const DEBT: i64 = -5_000;

    pub(crate) fn on_owner(&self) -> bool {
        self.on_owner.get()
    }
    pub(crate) fn note(&self, took: Duration) {
        let took = i64::try_from(took.as_micros()).unwrap_or(i64::MAX);
        let saved = self.saved.get().saturating_add(Self::SHORT).saturating_sub(took).clamp(Self::DEBT, Self::MOST);
        self.saved.set(saved);
        if saved >= Self::ENOUGH {
            self.on_owner.set(true);
        } else if saved <= 0 {
            self.on_owner.set(false);
        }
    }
}
struct Reader {
    sender: Sender<Request>,
    caller: Option<CellKey>,
}
impl Reader {
    fn read(
        &mut self,
        request: impl FnOnce(ReadReply) -> Request,
    ) -> Result<calc_func::ReferenceRead, String> {
        let (reply, result) = mpsc::channel();
        self.sender
            .send(request(reply))
            .map_err(|_| "XLL reader disconnected")?;
        result.recv().map_err(|_| "XLL reader disconnected")?
    }
}
/// A plain read's answer: the owner answers it with a value or a fault, never `Pending`.
fn value_read(read: calc_func::ReferenceRead) -> Result<CalcValue, String> {
    match read {
        calc_func::ReferenceRead::Value(value) => Ok(value),
        calc_func::ReferenceRead::Pending => Err("XLL plain read answered as pending".into()),
    }
}
impl UserFunctionContext for Reader {
    fn caller(&self) -> Option<CellKey> {
        self.caller
    }
    fn caller_area(&self) -> Option<calc_value::GridArea> {
        let (reply, area) = mpsc::channel();
        self.sender.send(Request::CallerArea(reply)).ok()?;
        area.recv().ok()?
    }
    fn set_volatile(&mut self, value: bool) {
        let _ = self.sender.send(Request::Volatile(value));
    }
    fn refuse(&mut self, reason: &'static str) -> String {
        self.refuse_by(reason, "dc-snz.2")
    }
    fn refuse_by(&mut self, reason: &'static str, owner: &'static str) -> String {
        let _ = self.sender.send(Request::Refuse(reason, owner));
        format!("{owner}: {reason}")
    }
    fn values_of(&mut self, reference: &ReferenceLike) -> Result<CalcValue, String> {
        self.read(|reply| Request::Read(reference.clone(), false, reply))
            .and_then(value_read)
    }
    fn argument_values_of(&mut self, reference: &ReferenceLike) -> Result<CalcValue, String> {
        self.read(|reply| Request::ArgumentRead(reference.clone(), false, reply))
            .and_then(value_read)
    }
    fn read_reference(
        &mut self,
        reference: &ReferenceLike,
    ) -> Result<calc_func::ReferenceRead, String> {
        self.read(|reply| Request::Read(reference.clone(), true, reply))
    }
    fn read_argument(
        &mut self,
        reference: &ReferenceLike,
    ) -> Result<calc_func::ReferenceRead, String> {
        self.read(|reply| Request::ArgumentRead(reference.clone(), true, reply))
    }
    fn request_reevaluation(&mut self, reason: calc_func::UserReevaluationReason) -> Result<(), String> {
        let (reply, result) = mpsc::channel();
        self.sender
            .send(Request::Reevaluate(reason, reply))
            .map_err(|_| "XLL reader disconnected")?;
        result.recv().map_err(|_| "XLL reader disconnected")?
    }
    fn worksheet_function(
        &mut self,
        name: &str,
        arguments: &[CalcValue],
    ) -> Result<CalcValue, String> {
        self.worksheet_function_for(name, arguments, "dc-snz.2")
    }
    fn worksheet_function_for(
        &mut self,
        name: &str,
        arguments: &[CalcValue],
        owner: &'static str,
    ) -> Result<CalcValue, String> {
        let (reply, result) = mpsc::channel();
        self.sender
            .send(Request::Worksheet(
                name.to_owned(),
                arguments.to_vec(),
                owner,
                reply,
            ))
            .map_err(|_| "XLL reader disconnected")?;
        result.recv().map_err(|_| "XLL reader disconnected")?
    }
}

/// The arguments with the references that the function takes as values already read. The worker
/// would ask the owner for each of them, and every question costs two changes of thread, which is
/// many times the cost of the call. A call that is being recorded keeps the worker's own steps.
pub(crate) fn read_arguments(
    function: &XllFunction,
    arguments: &[CalcValue],
    context: &mut dyn UserFunctionContext,
) -> Result<Vec<CalcValue>, String> {
    let mut arguments = arguments.to_vec();
    if crate::stage::enabled(&function.state.borrow().stage) {
        return Ok(arguments);
    }
    let kinds = function.registration.info.signature.arguments.iter();
    let kinds = kinds.filter(|kind| **kind != calc_xll_abi::XllType::AsyncHandle);
    for (argument, kind) in arguments.iter_mut().zip(kinds) {
        if let Some(reference) = argument.as_reference()
            && !kind.allows_reference()
        {
            match context.read_argument(reference)? {
                calc_func::ReferenceRead::Value(value) => *argument = value,
                calc_func::ReferenceRead::Pending => return Err(calc_xll_abi::UNCALCED_RETURN.into()),
            }
        }
        // An argument the function cannot take ends the call before the ones after it are read.
        if let Some(scalar) = kind.scalar()
            && (argument.as_error().is_some() || coerce(argument.clone(), scalar).is_err())
        {
            break;
        }
    }
    Ok(arguments)
}

pub(crate) fn submit(
    function: &XllFunction,
    pool: &Pool,
    arguments: &[CalcValue],
    caller: Option<CellKey>,
    has_context: bool,
) -> Result<PoolCall, String> {
    let (sender, receiver) = mpsc::channel();
    let info = function.registration.info.clone();
    let uses = function.registration.uses.get();
    let stage = function.state.borrow().stage.clone();
    let (sheets, sheet_names, active_sheet, hwnd, closed, main_thread, allocations, values_only) = {
        let state = function.state.borrow();
        (
            state.sheets.clone(),
            state.sheet_names.clone(),
            state.active_sheet,
            state.hwnd,
            state.closed,
            state.thread,
            state.allocations.clone(),
            state.values_only,
        )
    };
    if main_thread != crate::sys::current_thread_id() {
        return Err("dc-snz.2: invocation submitted outside owning main lane".into());
    }
    let arguments = arguments.to_vec();
    let arguments_for_owner = arguments.clone();
    let reading = reading_here();
    // The owner keeps both native modules resident from enqueue through the
    // physical return, including when the evaluator drops its activation.
    let mut pending = crate::callbacks::owned_pending(
        &function.state,
        &function.registration,
        crate::callbacks::AnswerBy::PoolWorker,
    )?;
    pending.completion.forwarded.store(true, Ordering::Release);
    let completion = pending.completion.clone();
    pool.sender
        .as_ref()
        .unwrap()
        .send(Box::new(move || {
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if !completion.active.load(Ordering::Acquire) {
                    return Err("dc-snz.23: canceled before native worker entry".into());
                }
                // Acquire separate Windows module leases on this thread. No Rc, RefCell,
                // arena pointer, libffi interface or evaluator borrow was sent from the STA.
                let module = Module::loaded(info.module.to_string_lossy().as_ref())?;
                let origin = Module::loaded(info.origin.to_string_lossy().as_ref())?;
                let state = Rc::new(RefCell::new(State {
                    modules: Vec::new(),
                    registrations: BTreeMap::new(),
                    names: BTreeMap::new(),
                    defined: BTreeMap::new(),
                    next_id: 1,
                    sheets,
                    sheet_names,
                    active_sheet,
                    events: BTreeMap::new(),
                    // The host's one registry: a callback result kept past this return stays
                    // valid until the add-in frees it, as in Excel (x13 MyRetainPool).
                    allocations,
                    diagnostics: Vec::new(),
                    hwnd,
                    thread: crate::sys::current_thread_id(),
                    closed,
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
                    workers: None,
                    pending_async: BTreeMap::new(),
                    async_continuations: false,
                    rtd: None,
                    stage,
                    values_only,
                    calculation_thread: true,
                    rtd_refused_on_calculation_thread: false,
                    ribbons: Default::default(),
                    ribbon_revision: 0,
                    registered_revision: 0,
                }));
                let cif = crate::invoke::call_interface(&info.signature);
                let registration = Rc::new(Registration {
                    info,
                    module,
                    origin,
                    uses: Cell::new(uses),
                    cif,
                    rtd_on_owner: Cell::new(false),
                    short: ShortCalls::default(),
                });
                let adapter = XllFunction {
                    early: false,
                    parallel: 1,
                    state: state.clone(),
                    registration,
                    bound: false,
                };
                let mut reader = Reader {
                    sender: sender.clone(),
                    caller,
                };
                let _reading = reading_with(reading);
                let start = Instant::now();
                let result = adapter.invoke_inline(
                    &arguments,
                    if has_context { Some(&mut reader) } else { None },
                );
                let took = start.elapsed();
                let mut state = state.borrow_mut();
                Ok((
                    result,
                    std::mem::take(&mut state.diagnostics),
                    state.rtd_refused_on_calculation_thread,
                    took,
                ))
            }));
            let (result, diagnostics, rtd_refused, took) = match run {
                Ok(Ok(value)) => value,
                Ok(Err(why)) => (Err(why), Vec::new(), false, Duration::MAX),
                Err(_) => (Err("dc-snz.2: native worker panicked".into()), Vec::new(), false, Duration::MAX),
            };
            completion.physical_returned.store(true, Ordering::Release);
            let _ = sender.send(Request::Done(result, diagnostics, rtd_refused, took));
        }))
        .map_err(|_| "native calculation pool stopped")?;
    pending.entered = true;
    Ok(PoolCall {
        state: function.state.clone(),
        function: function.clone(),
        arguments: arguments_for_owner,
        receiver,
        _pending: Some(pending),
        finished: false,
    })
}

pub(crate) struct PoolCall {
    // Cancel, disconnect replies, then release the owner. Drop order matters.
    _pending: Option<crate::callbacks::Pending>,
    receiver: Receiver<Request>,
    state: crate::native::Shared,
    /// The function and its arguments, to run again on the owner's thread when the calculation
    /// thread's call asked xlfRtd (dc-8lrg4).
    function: XllFunction,
    arguments: Vec<CalcValue>,
    finished: bool,
}
impl std::fmt::Debug for PoolCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoolCall")
            .field("finished", &self.finished)
            .finish()
    }
}
impl PoolCall {
    fn service(
        &mut self,
        request: Request,
        context: &mut Option<&mut dyn UserFunctionContext>,
    ) -> Option<Result<CalcValue, String>> {
        match request {
            Request::ArgumentRead(reference, typed, reply) => {
                let result = context
                    .as_mut()
                    .ok_or("XLL has no formula reader".to_owned())
                    .and_then(|c| {
                        if typed {
                            c.read_argument(&reference)
                        } else {
                            c.argument_values_of(&reference)
                                .map(calc_func::ReferenceRead::Value)
                        }
                    });
                let _ = reply.send(result);
            }
            Request::Read(reference, typed, reply) => {
                let result = context
                    .as_mut()
                    .ok_or("XLL has no formula reader".to_owned())
                    .and_then(|c| {
                        if typed {
                            c.read_reference(&reference)
                        } else {
                            c.values_of(&reference).map(calc_func::ReferenceRead::Value)
                        }
                    });
                let _ = reply.send(result);
            }
            Request::Reevaluate(reason, reply) => {
                let result = context
                    .as_mut()
                    .ok_or("XLL has no formula reader".to_owned())
                    .and_then(|c| c.request_reevaluation(reason));
                let _ = reply.send(result);
            }
            Request::Worksheet(name, arguments, owner, reply) => {
                let result = context
                    .as_mut()
                    .ok_or("XLL has no formula reader".to_owned())
                    .and_then(|c| c.worksheet_function_for(&name, &arguments, owner));
                let _ = reply.send(result);
            }
            Request::Refuse(reason, owner) => {
                if let Some(c) = context {
                    c.refuse_by(reason, owner);
                }
            }
            Request::CallerArea(reply) => {
                let _ = reply.send(context.as_ref().and_then(|own| own.caller_area()));
            }
            Request::Volatile(value) => {
                if let Some(c) = context {
                    c.set_volatile(value);
                }
            }
            Request::Done(_, diagnostics, true, _) => {
                // Excel (rtd1 G, 2026-12-10): xlfRtd on a calculation thread answers
                // xlretFailed for a topic Excel does not know, and Excel calls the whole
                // function again on the main thread, where the topic connects; from then on a
                // call to that topic is served once. Here the call runs again on the owner's
                // thread, whose answer is the cell's, and the function stays there.
                self.state.borrow_mut().diagnostics.extend(diagnostics);
                self.function.registration.rtd_on_owner.set(true);
                self.finished = true;
                let context = context.as_mut().map(|context| &mut **context as &mut dyn UserFunctionContext);
                return Some(self.function.invoke_inline(&self.arguments, context));
            }
            Request::Done(result, diagnostics, false, took) => {
                self.function.registration.short.note(took);
                self.state.borrow_mut().diagnostics.extend(diagnostics);
                if let Err(why) = &result
                    && let Some(context) = context
                {
                    crate::native::refuse_native_error(*context, why);
                }
                self.finished = true;
                return Some(result);
            }
        }
        None
    }
}

impl calc_func::UserFunctionInvocation for PoolCall {
    fn resume(
        &mut self,
        context: &mut dyn UserFunctionContext,
        quantum: u64,
    ) -> Result<calc_func::UserFunctionStep, String> {
        if self.finished {
            return Err("native pool activation already completed".into());
        }
        let mut context = Some(context);
        for _ in 0..quantum.clamp(1, 64) {
            match self.receiver.try_recv() {
                Ok(request) => {
                    if let Some(result) = self.service(request, &mut context) {
                        return result.map(calc_func::UserFunctionStep::Complete);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    return Err(context
                        .as_mut()
                        .unwrap()
                        .refuse_by("native worker disconnected", "dc-snz.23"));
                }
            }
        }
        Ok(calc_func::UserFunctionStep::Suspended)
    }
}

pub(crate) fn invoke(
    function: &XllFunction,
    pool: &Pool,
    arguments: &[CalcValue],
    mut context: Option<&mut dyn UserFunctionContext>,
) -> Result<CalcValue, String> {
    let read;
    let arguments = match &mut context {
        Some(context) => {
            read = read_arguments(function, arguments, *context)?;
            &read
        }
        None => arguments,
    };
    let mut call = submit(
        function,
        pool,
        arguments,
        context.as_ref().and_then(|c| c.caller()),
        context.is_some(),
    )?;
    loop {
        let request = call
            .receiver
            .recv()
            .map_err(|_| "native worker disconnected")?;
        if let Some(result) = call.service(request, &mut context) {
            return result;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_calls_come_to_the_owner_and_long_ones_go_back() {
        let calls = ShortCalls::default();
        let note = |count: u32, micros| (0..count).for_each(|_| calls.note(Duration::from_micros(micros)));
        note(7, 5);
        assert!(!calls.on_owner());
        note(1, 5);
        assert!(calls.on_owner());
        // A short function, interrupted now and then on a busy machine.
        for _ in 0..50 {
            note(1000, 5);
            assert!(calls.on_owner());
            note(1, 20_000);
        }
        assert!(calls.on_owner());
        note(1, 60_000);
        assert!(!calls.on_owner(), "a really long call");
        note(50, 5);
        assert!(!calls.on_owner(), "it has to be made good");
        note(20, 5);
        assert!(calls.on_owner());
        // Long every so often, and always a little long.
        for _ in 0..5 {
            note(1, 100_000);
            note(40, 5);
            assert!(!calls.on_owner());
        }
        note(1000, 5);
        note(1000, 200);
        assert!(!calls.on_owner());
    }
}

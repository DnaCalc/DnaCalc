use crate::callback_abi::{CallbackReply, ResultWrite, operands};
use crate::old::OLD_CALL;
use crate::native::{Module, Registration, RegistrationInfo, Shared, current_sheet};
use calc_func::UserFunctionContext;
use calc_value::{CalcValue, CoreRef, ExcelText, ReferenceLike, WorksheetErrorCode};
use calc_xll_abi::*;
use std::{
    cell::Cell,
    collections::{BTreeSet, HashMap},
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

/// Bytes xlStack keeps back from the measured headroom: Excel's 87,119-byte shortfall below the
/// caller's own headroom, less about 2 KiB of host frames between the add-in and this measure.
const XL_STACK_RESERVE: usize = 85_000;
/// What kind of entry a frame belongs to. The kind decides which callbacks are served.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameKind {
    /// A registered function or command entered from a cell, a command or `Application.Run`.
    Entry,
    /// An entry registered as a macro command (macro_type 2).
    Macro,
    /// xlAutoOpen, xlAutoClose and the other lifecycle exports.
    Lifecycle,
    /// xlAutoFree12 releasing a DLLFree result: only xlFree is served.
    FreeOnly,
}
pub(crate) struct Frame<'a> {
    pub kind: FrameKind,
    pub state: Shared,
    pub module: Rc<Module>,
    pub origin: Rc<Module>,
    pub context: Option<&'a mut dyn UserFunctionContext>,
    pub signature: Option<XllSignature>,
    pub provider: Option<crate::RtdProvider>,
    pub rtd_subscriptions: BTreeSet<calc_func::RtdLease>,
    /// Callback results Excel keeps valid until the calling function returns (xlfCall).
    pub transient: Vec<Arena>,
    /// Set when a callback answered status 64 (`xlretUncalced`) in this attempt: the attempt's
    /// return is discarded (answer 13 B.5), and from then on only xlFree is served.
    pub uncalced: bool,
    /// The sheet that was active when a command began. References without a sheet mean it (Excel 16.0.20729).
    pub began: Option<calc_value::SheetId>,
    /// Where the stack stood when the add-in called back. An unoptimized build takes much more of it before it answers.
    pub called_at: usize,
    /// The C API calls made in this frame, when its call is recorded (dc-svxa0), and how many
    /// came after the listed ones.
    pub stage: Option<(Vec<crate::stage::CallbackCrossing>, u64)>,
}
impl Frame<'_> {
    pub fn lifecycle(state: Shared, module: Rc<Module>) -> Self {
        Self {
            kind: FrameKind::Lifecycle,
            state,
            origin: module.clone(),
            module,
            context: None,
            signature: None,
            provider: None,
            rtd_subscriptions: BTreeSet::new(),
            transient: Vec::new(),
            uncalced: false,
            began: None,
            called_at: 0,
            stage: None,
        }
    }
    /// The frame xlAutoFree12 runs in: the registration's modules, the calling formula's
    /// context (so a refused callback refuses that formula), no signature.
    pub fn free_only<'b>(
        state: Shared,
        module: Rc<Module>,
        origin: Rc<Module>,
        context: Option<&'b mut dyn UserFunctionContext>,
    ) -> Frame<'b> {
        Frame {
            kind: FrameKind::FreeOnly,
            state,
            module,
            origin,
            context,
            signature: None,
            provider: None,
            rtd_subscriptions: BTreeSet::new(),
            transient: Vec::new(),
            uncalced: false,
            began: None,
            called_at: 0,
            stage: None,
        }
    }
}

impl CallbackReply {
    unsafe fn apply(self, frame: Option<&mut Frame<'_>>, result: *mut XlOper12) -> i32 {
        if let Some(frame) = frame {
            if let Some(why) = &self.refusal {
                refuse(frame, why);
            }
            if result.is_null()
                && let ResultWrite::Operand(oper) = &self.write
            {
                // Nobody receives this operand, so nobody can free it.
                free(&frame.state, oper);
            }
        }
        unsafe { self.write_result(result) }
    }
}
thread_local! { static FRAME:Cell<*mut Frame<'static>>=const{Cell::new(std::ptr::null_mut())}; }
/// The second goes back after the first: how the windows are scaled that the code makes.
pub(crate) struct FrameGuard(*mut Frame<'static>, #[allow(dead_code, reason = "held for its drop")] Option<calc_xll_abi::AddinScreen>);
impl Drop for FrameGuard {
    fn drop(&mut self) {
        FRAME.with(|f| f.set(self.0));
    }
}
/// The caller must keep the frame alive and exclusively accessible through callbacks until
/// the returned guard is dropped. A frame and its guard never leave their owning thread.
///
/// A callback has the frame to itself while it is answered ([`dispatch`] withdraws it). When
/// its answer runs add-in code that may call back in turn, it lends the frame out again with
/// this function, for as long as that code runs.
pub(crate) unsafe fn enter(frame: &mut Frame<'_>) -> FrameGuard {
    let ptr = frame as *mut Frame<'_> as *mut Frame<'static>;
    FrameGuard(FRAME.with(|f| f.replace(ptr)), Some(calc_xll_abi::AddinScreen::addin()))
}

/// Borrow the same invocation used by the Excel C API. Temporarily withdraw the frame
/// while Rust reads through it, so reentry cannot alias its mutable context.
pub(crate) fn with_workbook_context<T>(
    state: &Shared,
    call: impl FnOnce(&mut dyn UserFunctionContext) -> Result<T, String>,
) -> Result<T, String> {
    try_with_workbook_context(state, call)?
        .ok_or_else(|| "dc-snz.2: no admitted worksheet invocation".into())
}

/// Absence of a worksheet invocation permits the Automation command/event route. A foreign,
/// free-only or uncalced frame is an actual refusal and must never use that fallback.
pub(crate) fn try_with_workbook_context<T>(
    state: &Shared,
    call: impl FnOnce(&mut dyn UserFunctionContext) -> Result<T, String>,
) -> Result<Option<T>, String> {
    FRAME.with(|active| {
        let pointer = active.get();
        if pointer.is_null() {
            return Ok(None);
        }
        // The native entry and guard keep this owning-thread frame alive.
        let frame = unsafe { &mut *pointer };
        if !Rc::ptr_eq(&frame.state, state) || frame.kind == FrameKind::FreeOnly || frame.uncalced {
            return Err("dc-snz.2: workbook read outside the owning XLL invocation".into());
        }
        let Some(context) = frame.context.as_deref_mut() else {
            return Ok(None);
        };
        active.set(std::ptr::null_mut());
        let _restore = FrameGuard(pointer, None);
        call(context).map(Some)
    })
}

pub(crate) struct Completion {
    pub result: Mutex<Option<Result<CalcValue, String>>>,
    pub ready: Condvar,
    pub forwarded: AtomicBool,
    pub active: AtomicBool,
    /// Pool calls: the native entry returned and the worker dropped its module leases
    /// (`worker.rs`). Native async calls never set it.
    pub physical_returned: AtomicBool,
    /// Native async calls: `xlAsyncReturn` was accepted or refused for this handle. This is
    /// completion observed, not module quiescence: the add-in thread may still run module code,
    /// so the module stays resident (dc-1nbp.25).
    pub async_return_observed: AtomicBool,
}
impl Completion {
    /// The call has handed its result back (or tried to): its registry entry may go.
    pub fn is_settled(&self) -> bool {
        self.physical_returned.load(Ordering::Acquire)
            || self.async_return_observed.load(Ordering::Acquire)
    }
}
pub(crate) struct PendingOwner {
    pub completion: Arc<Completion>,
    pub registration: Rc<Registration>,
}
static ASYNC: OnceLock<Mutex<HashMap<usize, Arc<Completion>>>> = OnceLock::new();
static NEXT_ASYNC: AtomicUsize = AtomicUsize::new(1);
fn asynchronous() -> &'static Mutex<HashMap<usize, Arc<Completion>>> {
    ASYNC.get_or_init(|| Mutex::new(HashMap::new()))
}
pub(crate) struct Pending {
    pub key: usize,
    pub completion: Arc<Completion>,
    state: std::rc::Weak<std::cell::RefCell<crate::native::State>>,
    pub entered: bool,
}
impl Pending {
    /// The native entry of an asynchronous function begins. From here an add-in thread may call
    /// xlAsyncReturn and keep running module code: neither module is freed before process exit.
    pub fn enter(&mut self, registration: &Registration) {
        self.entered = true;
        registration.module.async_issued.set(true);
        registration.origin.async_issued.set(true);
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(state) = self.state.upgrade() {
            let lock = self.completion.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let outstanding =
                self.entered && !self.completion.is_settled();
            self.completion.active.store(false, Ordering::Release);
            drop(lock);
            if outstanding {
                // Revocation ends authorization, not execution in native code.
                // Keep the registration/module lease and a refusing C API tombstone
                // until that task attempts its return (or the process exits).
                return;
            }
            // While a panic ends a call the state can still be in use: the entry then stays, revoked.
            if let Ok(mut state) = state.try_borrow_mut() {
                state.pending_async.remove(&self.key);
            }
        }
        cancel(self.key);
    }
}
/// How a pending call hands its result back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnswerBy {
    /// The add-in calls `xlAsyncReturn` with the handle it was given.
    AsyncReturn,
    /// The entry returns on a worker of the host's pool. The add-in never sees a handle, so
    /// an `xlAsyncReturn` that happens to name this key must not settle the call.
    PoolWorker,
}
pub(crate) fn pending(answer: AnswerBy) -> Result<Pending, String> {
    let completion = Arc::new(Completion {
        result: Mutex::new(None),
        ready: Condvar::new(),
        forwarded: AtomicBool::new(false),
        active: AtomicBool::new(true),
        physical_returned: AtomicBool::new(false),
        async_return_observed: AtomicBool::new(false),
    });
    // Never reuse an address/token: a late completion must not become a later call's result.
    let key = NEXT_ASYNC
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .map_err(|_| "dc-snz.2: async handle space exhausted")?;
    if answer == AnswerBy::AsyncReturn {
        asynchronous()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, completion.clone());
    }
    Ok(Pending {
        key,
        completion,
        state: std::rc::Weak::new(),
        entered: false,
    })
}
pub(crate) fn owned_pending(
    state: &Shared,
    registration: &Rc<Registration>,
    answer: AnswerBy,
) -> Result<Pending, String> {
    let mut pending = pending(answer)?;
    pending.state = Rc::downgrade(state);
    state.borrow_mut().pending_async.insert(
        pending.key,
        PendingOwner {
            completion: pending.completion.clone(),
            registration: registration.clone(),
        },
    );
    Ok(pending)
}
pub(crate) fn wait(key: usize, completion: &Completion) -> Result<CalcValue, String> {
    let lock = completion
        .result
        .lock()
        .map_err(|_| "async result lock poisoned")?;
    let (mut lock, status) = completion
        .ready
        .wait_timeout_while(lock, Duration::from_secs(10), |r| r.is_none())
        .map_err(|_| "async result lock poisoned")?;
    completion.active.store(false, Ordering::Release);
    if status.timed_out() && lock.is_none() {
        return Err("dc-snz.2: XLL async completion timed out".into());
    }
    asynchronous().lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&key);
    lock.take().ok_or("missing async completion")?
}
pub(crate) fn cancel(key: usize) {
    let held = asynchronous().lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&key);
    if let Some(held) = held {
        let _lock = held.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        held.active.store(false, Ordering::Release);
    }
}

/// Main executable's MdCallBack12 export forwards here. No registry is global: the active
/// invocation supplies it. Only asynchronous completion handles cross the thread boundary.
/// # Safety
/// Arguments must be live ABI operands for the duration of the call; result must be writable
/// when nonnull. An untrusted native DLL cannot be isolated by this in-process adapter.
pub unsafe fn dispatch(
    function: i32,
    count: i32,
    args: *const *mut XlOper12,
    result: *mut XlOper12,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let (call, operands_as_given) = (function, args);
        // The operands of Excel4 are XLOPERs behind these pointers.
        let old = function > 0 && function & OLD_CALL != 0;
        let function = if old { function & !OLD_CALL } else { function };
        let pointers = match operands(count, args) {
            Ok(pointers) => pointers,
            Err(status) => {
                if old && !result.is_null() {
                    crate::old::fail(result as usize);
                }
                return status;
            }
        };
        // A null pointer is an omitted argument (Excel 16.0.20729).
        let mut missing = XlOper12 { xltype: XL_MISSING, ..XlOper12::default() };
        let missing = &raw mut missing;
        let args: Vec<_> = pointers.into_iter().map(|own| if own.is_null() && !old { missing } else { own }).collect();
        let args = args.as_slice();
        if function == XL_ASYNC_RETURN && !old {
            return async_return(args, result);
        }
        FRAME.with(|active| {
            // Withdrawn while it is answered: add-in code that the answer runs must not get a
            // second reference to a frame this callback still holds. `enter` lends it again.
            let ptr = active.replace(std::ptr::null_mut());
            if ptr.is_null() {
                return from_a_macro(call, count, operands_as_given, result);
            }
            let _restore = FrameGuard(ptr, Some(calc_xll_abi::AddinScreen::program()));
            let frame = &mut *ptr;
            frame.called_at = &raw const old as usize;
            let status = if old {
                serve_old(frame, function, args, result)
            } else {
                serve(frame, function, args, result)
            };
            calc_xll_abi::log(|| {
                // xlFree has emptied its operands.
                let args: Vec<_> = if function == XL_FREE_FN { Vec::new() } else { args.iter().map(|own| calc_xll_abi::brief(*own)).collect() };
                let result = if status == SUCCESS { calc_xll_abi::brief(result) } else { String::new() };
                format!("{}({}) in {:?} -> {status} {result}", crate::stage::callback_name(function), args.join(", "), frame.kind)
            });
            if let Some((calls, dropped)) = &mut frame.stage {
                if calls.len() < crate::stage::CALLBACK_LIMIT {
                    calls.push(crate::stage::CallbackCrossing {
                        function,
                        name: crate::stage::callback_name(function),
                        count,
                        status,
                    });
                } else {
                    *dropped += 1;
                }
            }
            status
        })
    }))
    .unwrap_or(FAILED)
}

thread_local! { static HOST: std::cell::RefCell<std::rc::Weak<std::cell::RefCell<crate::native::State>>> = const { std::cell::RefCell::new(std::rc::Weak::new()) }; }
/// `state` is that of the add-ins that this thread's VBA calls.
pub(crate) fn serve_macros(state: &Shared) {
    HOST.with(|own| own.replace(Rc::downgrade(state)));
}

/// VBA called an add-in's library with a `Declare`. "From within an XLL command that Excel has called directly or via VBA",
/// says Microsoft: such a call has the rights of a command, on the workbook whose macro runs, or of a worksheet function when
/// a formula called the VBA.
unsafe fn from_a_macro(call: i32, count: i32, args: *const *mut XlOper12, result: *mut XlOper12) -> i32 {
    let Some(state) = HOST.with(|own| own.borrow().upgrade()) else { return FAILED };
    let running = {
        let Ok(state) = state.try_borrow() else { return FAILED };
        // Which add-in calls isn't told. It matters to `xlGetName` and to registering, for more than one.
        let module = state.modules.first().cloned();
        let unsure = state.modules.len() > 1 && matches!(call & !OLD_CALL, XL_GET_NAME | XLF_REGISTER | XLF_UNREGISTER);
        state.vba.clone().zip(module.filter(|_| !unsure))
    };
    // What xlfCall answers would live as long as the function that called it, whose end isn't seen here.
    let Some((running, module)) = running.filter(|_| call & !OLD_CALL != XLF_CALL) else { return FAILED };
    let mut status = None;
    let in_a_formula = (running.formula)(&mut |context| {
        let mut frame = Frame::free_only(state.clone(), module.clone(), module.clone(), Some(context));
        frame.kind = FrameKind::Entry;
        // SAFETY: as below.
        let _guard = unsafe { enter(&mut frame) };
        status = Some(unsafe { dispatch(call, count, args, result) });
    });
    if in_a_formula {
        return status.unwrap_or(FAILED);
    }
    let workbook = (running.workbook)();
    if workbook.is_none() && call & !OLD_CALL != XL_FREE_FN {
        return FAILED;
    }
    struct Before(Shared, Option<Rc<dyn calc_xll_values::MacroWorkbook>>);
    impl Drop for Before {
        fn drop(&mut self) {
            self.0.borrow_mut().workbook = self.1.take();
        }
    }
    let mut frame = Frame::lifecycle(state.clone(), module);
    frame.kind = FrameKind::Macro;
    frame.began = workbook.as_ref().and_then(|own| own.active_sheet());
    let before = std::mem::replace(&mut state.borrow_mut().workbook, workbook);
    let _before = Before(state, before);
    // SAFETY: the frame outlives the guard, and nothing else uses it.
    let _guard = unsafe { enter(&mut frame) };
    unsafe { dispatch(call, count, args, result) }
}

/// One `Excel4` callback of the active frame: `XLOPER`s behind the pointers, the answers of `Excel12`.
unsafe fn serve_old(
    frame: &mut Frame<'_>,
    function: i32,
    args: &[*mut XlOper12],
    result: *mut XlOper12,
) -> i32 {
    /// No type of Excel's: the result operand has not been written.
    const UNTOUCHED: u32 = u32::MAX;
    unsafe {
        if function == XL_FREE_FN {
            for at in args.iter().map(|arg| *arg as usize).filter(|at| *at != 0) {
                free_old(&frame.state, at);
                crate::old::freed(at);
            }
            return SUCCESS;
        }
        let mut wide = crate::old::Wide::default();
        let args: Vec<_> = args.iter().map(|arg| wide.pass(*arg as usize)).collect();
        if result.is_null() {
            return serve(frame, function, &args, result);
        }
        let mut own = XlOper12 { xltype: UNTOUCHED, ..XlOper12::default() };
        let status = serve(frame, function, &args, &mut own);
        if own.xltype == UNTOUCHED {
            if matches!(status, INVALID_COUNT | INVALID_OPER) {
                crate::old::fail(result as usize);
            }
            return status;
        }
        let mut memory = crate::old::Operands::default();
        let fits = memory.answer(&own, function, result as usize);
        free(&frame.state, &own);
        if let Some(key) = crate::old::key(result as usize) {
            let allocations = frame.state.borrow().allocations.clone();
            allocations.lock().unwrap().insert(
                key,
                crate::native::CallbackAllocation {
                    owner: frame.origin.handle as usize,
                    _arena: Arena::new(),
                    _old: memory,
                },
            );
        }
        if fits { status } else { FAILED }
    }
}
/// Release the memory behind an `XLOPER` that `Excel4` gave out.
pub(crate) unsafe fn free_old(state: &Shared, at: usize) {
    if let Some(key) = unsafe { crate::old::key(at) } {
        let allocations = state.borrow().allocations.clone();
        allocations.lock().unwrap().remove(&key);
    }
}

/// One callback of the active frame.
unsafe fn serve(
    frame: &mut Frame<'_>,
    function: i32,
    args: &[*mut XlOper12],
    result: *mut XlOper12,
) -> i32 {
    unsafe {
        if frame.kind == FrameKind::FreeOnly && function != XL_FREE_FN {
            // Excel 16.0.20527 terminated when xlAutoFree12 called xlStack, xlGetName,
            // xlfCaller and SUM (x13 batch, MyFreeFrame(2)); xlFree there returns 0. The host
            // cannot crash in Excel's place: it fails the callback and refuses the formula.
            return CallbackReply::refused(
                FAILED,
                format!("dc-6332.13: callback {function} from xlAutoFree12 terminates Excel 16.0.20527"),
            )
            .apply(Some(frame), result);
        }
        if frame.uncalced && function != XL_FREE_FN {
            // After status 64 an add-in may only free and return (Microsoft's xlretUncalced
            // contract). Excel 16.0.20527 answers anything else with 64 again and leaves the
            // result operand untouched (x17 MyUcAgain: a second xlCoerce and xlfCaller).
            return CallbackReply::status(UNCALCED).apply(Some(frame), result);
        }
        if matches!(function, XLF_CALL | XLF_REGISTER_ID) {
            return crate::call::dispatch(frame, function, args, result);
        }
        let reply = answer(frame, function, args, result.is_null());
        reply.apply(Some(frame), result)
    }
}

/// The C-ABI entry an add-in recompiled off Windows calls through its own `Excel12v`
/// (`DnaCalcBindMdCallBack12`, xlcall.c): the argument order of Excel's MdCallBack12.
///
/// # Safety
/// As [`dispatch`].
pub unsafe extern "C" fn md_callback12(
    function: i32,
    count: i32,
    args: *const *mut XlOper12,
    result: *mut XlOper12,
) -> i32 {
    unsafe { dispatch(function, count, args, result) }
}

/// The most posted macros that wait: an add-in that posts without end loses the later ones.
const MOST_POSTS: usize = 65_536;
/// Names of registered macros that add-in threads asked the host to run, oldest first (dc-f3f0p).
static MACRO_POSTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The doorbell an add-in rings from any thread to have one of its registered macros run in a
/// command frame on the host's owning thread: Excel-DNA's SyncMacro behind QueueAsMacro, where
/// Excel posts a window message and calls Application.Run. The host never runs anything here;
/// [`crate::XllHost::run_queued_macros`] does, on its own thread. `name` is NUL-terminated UTF-16.
///
/// # Safety
/// `name` is null or points at a readable NUL-terminated UTF-16 string.
pub unsafe extern "C" fn post_macro12(name: *const u16) {
    if name.is_null() {
        return;
    }
    let mut units = Vec::new();
    let mut at = name;
    while units.len() < 4096 {
        let unit = unsafe { at.read_unaligned() };
        if unit == 0 {
            break;
        }
        units.push(unit);
        at = unsafe { at.add(1) };
    }
    let mut posts = MACRO_POSTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if posts.len() < MOST_POSTS {
        posts.push(String::from_utf16_lossy(&units));
    }
}

/// Remove and return the posted macro names that `owns` accepts, in posting order.
pub(crate) fn take_macro_posts(owns: impl Fn(&str) -> bool) -> Vec<String> {
    let mut posts = MACRO_POSTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mine, rest) = std::mem::take(&mut *posts).into_iter().partition(|n| owns(n));
    *posts = rest;
    mine
}

/// Whether a posted macro name that `owns` accepts waits.
pub(crate) fn has_macro_post(owns: impl Fn(&str) -> bool) -> bool {
    MACRO_POSTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().any(|name| owns(name))
}

pub(crate) fn refuse_frame(frame: &mut Frame<'_>, why: &str) {
    refuse(frame, why)
}
/// What a values-only host answers an add-in's xlfCaller inside a formula.
const VALUES_ONLY_CALLER: &str = "dc-iopjy: xlfCaller needs a workbook: open in DNA Calc";
fn refuse(frame: &mut Frame<'_>, why: &str) {
    calc_xll_abi::log(|| format!("refused: {why}"));
    if let Some(context) = &mut frame.context {
        if why == VALUES_ONLY_CALLER {
            // The fault calc-fml records when a values-only formula asks for its caller.
            context.refuse_by("formula requires a workbook", "dc-iopjy");
            frame.state.borrow_mut().refusal(why);
            return;
        }
        context.refuse_by(
            "an XLL callback is not modelled",
            if why.starts_with("dc-snz.23:") {
                "dc-snz.23"
            } else if why.starts_with("dc-6332.13:") {
                "dc-6332.13"
            } else {
                "dc-snz.2"
            },
        );
    }
    frame.state.borrow_mut().refusal(why);
}
fn err(why: impl Into<String>) -> (i32, String) {
    (FAILED, why.into())
}
unsafe fn sheet_callback(
    frame: &mut Frame<'_>,
    function: i32,
    args: &[*mut XlOper12],
) -> CallbackReply {
    if args.len() > 1 || (function == XL_SHEET_NM && args.len() != 1) {
        return CallbackReply::status(INVALID_COUNT);
    }
    let workbook = match frame.kind {
        FrameKind::Macro => frame.state.borrow().looked_at(),
        _ => None,
    };
    let selected = current_sheet(&frame.context)
        .or_else(|| workbook.as_ref().and_then(|workbook| workbook.active_sheet()))
        .or(frame.state.borrow().active_sheet);
    let sheet = if let Some(arg) = args.first() {
        let oper = unsafe { (*arg).read_unaligned() };
        match oper.xltype & TYPE_MASK {
            XL_SREF => selected,
            XL_REF => frame
                .state
                .borrow()
                .sheets
                .decode(unsafe { oper.value.reference.sheet }),
            XL_STR if function == XL_SHEET_ID => {
                let value = unsafe { from_oper(*arg, &frame.state.borrow().sheets, selected) };
                let Ok(name) = value.and_then(|v| text(&v).map_err(|(_, why)| why)) else {
                    return CallbackReply::status(INVALID_OPER);
                };
                let named = workbook.as_ref().and_then(|workbook| workbook.sheet_named(&name));
                named.or_else(|| sheet_by_name(&frame.state.borrow().sheet_names, selected, &name))
            }
            _ => return CallbackReply::status(INVALID_OPER),
        }
    } else {
        selected
    };
    let Some(sheet) = sheet else {
        return CallbackReply::status(FAILED);
    };
    if function == XL_SHEET_ID {
        let id = frame.state.borrow_mut().sheets.encode(sheet);
        CallbackReply::operand(XlOper12 {
            value: XlValue12 {
                reference: XlReference12 {
                    table: std::ptr::null_mut(),
                    sheet: id,
                },
            },
            xltype: XL_REF,
        })
    } else {
        let name = workbook
            .and_then(|workbook| workbook.sheet_name(sheet).ok())
            .or_else(|| frame.state.borrow().sheet_names.get(&sheet).cloned());
        let Some(name) = name else {
            return CallbackReply::status(FAILED);
        };
        let value = CalcValue::text(ExcelText::from_interop_assignment(&name));
        match unsafe { publish(frame, function, args, &value) } {
            Ok(oper) => CallbackReply::operand(oper),
            Err(_) => CallbackReply::status(FAILED),
        }
    }
}
fn text(value: &CalcValue) -> Result<String, (i32, String)> {
    match value.core_ref() {
        CoreRef::Text(t) => String::from_utf16(t.utf16_code_units())
            .map_err(|_| err("invalid UTF-16 callback text")),
        _ => Err(err("callback requires text")),
    }
}
pub(crate) fn allocation_key(oper: &XlOper12) -> Option<usize> {
    unsafe {
        match oper.xltype & TYPE_MASK {
            XL_STR => Some(oper.value.string as usize),
            XL_MULTI => Some(oper.value.array.values as usize),
            XL_REF => Some(oper.value.reference.table as usize),
            _ => None,
        }
    }
}
/// References to the caller's own cells come without a sheet: INDIRECT and OFFSET, by Excel's function numbers.
const XLF_INDIRECT: i32 = 148;
const XLF_OFFSET: i32 = 78;

fn single_reference(area: &calc_value::GridArea) -> XlOper12 {
    let rectangle = XlRef12 {
        row_first: (area.first().row() - 1) as i32,
        row_last: (area.last().row() - 1) as i32,
        col_first: (area.first().column() - 1) as i32,
        col_last: (area.last().column() - 1) as i32,
    };
    XlOper12 { value: XlValue12 { single_reference: XlSRef12 { count: 1, rectangle } }, xltype: XL_SREF }
}
/// The result operand for a callback's value. Str/Multi/Ref storage is registered as a
/// callback allocation until the add-in calls xlFree on it (or its module is removed).
unsafe fn publish(
    frame: &mut Frame<'_>,
    function: i32,
    args: &[*mut XlOper12],
    value: &CalcValue,
) -> Result<XlOper12, String> {
    if function == XL_GET_HWND {
        return Ok(XlOper12 {
            value: XlValue12 {
                integer: frame.state.borrow().hwnd as i32,
            },
            xltype: XL_INT,
        });
    }
    let integer_coercion = function == XL_COERCE
        && args.get(1).is_some_and(|p| {
            let kind = unsafe { (*p).read_unaligned() };
            match kind.xltype & TYPE_MASK {
                XL_INT => unsafe { kind.value.integer == XL_INT as i32 },
                XL_NUM => unsafe { kind.value.number == XL_INT as f64 },
                _ => false,
            }
        });
    if function == XL_STACK || function == XL_EVENT_REGISTER || integer_coercion {
        return Ok(XlOper12::integer(value.as_number().unwrap_or(0.) as i32));
    }
    if function == XLF_CALLER {
        if let Some(area) = frame.context.as_ref().and_then(|c| c.caller_area()) {
            return Ok(XlOper12 {
                value: XlValue12 {
                    single_reference: XlSRef12 {
                        count: 1,
                        rectangle: XlRef12 {
                            row_first: (area.first().row() - 1) as i32,
                            row_last: (area.last().row() - 1) as i32,
                            col_first: (area.first().column() - 1) as i32,
                            col_last: (area.last().column() - 1) as i32,
                        },
                    },
                },
                xltype: XL_SREF,
            });
        }
    }
    // On the active sheet Excel gives both without a sheet, until a command goes to another one.
    if matches!(function, XLF_ACTIVE_CELL | XLF_SELECTION | calc_xll_values::XLF_GET_DOCUMENT)
        && let Some([area]) = value.as_reference().map(|own| own.areas())
        && frame.state.borrow().workbook.as_ref().and_then(|own| own.active_sheet()) == Some(area.sheet())
        && frame.began.is_none_or(|began| began == area.sheet())
    {
        return Ok(single_reference(area));
    }
    // A formula gets a reference to its own sheet without one.
    if matches!(function & !XL_INTL, XLF_INDIRECT | XLF_OFFSET | XLF_EVALUATE)
        && frame.kind == FrameKind::Entry
        && let Some([area]) = value.as_reference().map(|own| own.areas())
        && let Some(sheet) = frame.context.as_ref().and_then(|own| own.caller()).map(|own| own.sheet())
        && sheet == area.sheet()
        && frame.state.borrow().sheet_names.contains_key(&sheet)
    {
        return Ok(single_reference(area));
    }
    let mut arena = Arena::new();
    let oper = arena.oper(value, &mut frame.state.borrow_mut().sheets)?;
    if let Some(key) = allocation_key(&oper) {
        let allocations = frame.state.borrow().allocations.clone();
        allocations.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(
            key,
            crate::native::CallbackAllocation {
                owner: frame.origin.handle as usize,
                _arena: arena,
                _old: Default::default(),
            },
        );
    }
    Ok(oper)
}
/// Release the host storage behind one operand, if the host allocated it.
pub(crate) fn free(state: &Shared, oper: &XlOper12) {
    if let Some(key) = allocation_key(oper) {
        let allocations = state.borrow().allocations.clone();
        allocations.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&key);
    }
}
/// xlFree on the caller's own operand, as Excel 16.0.20527 does it (x13 batch, MyFreeProbe):
/// the storage is released, the pointer word of a Str/Multi operand becomes null, the type
/// becomes xltypeMissing for every kind (Num, SRef and Ref too), and the other value bytes are
/// kept. A second xlFree of the same operand then succeeds and releases nothing. The Ref table
/// pointer is nulled as the documentation says; the batch only saw Refs with a null table.
unsafe fn free_operand(state: &Shared, pointer: *mut XlOper12) {
    let oper = unsafe { pointer.read_unaligned() };
    free(state, &oper);
    unsafe {
        if matches!(oper.xltype & TYPE_MASK, XL_STR | XL_MULTI | XL_REF) {
            pointer.cast::<usize>().write_unaligned(0);
        }
        std::ptr::addr_of_mut!((*pointer).xltype).write_unaligned(XL_MISSING);
    }
}

unsafe fn async_return(args: &[*mut XlOper12], result: *mut XlOper12) -> i32 {
    if args.len() != 2 {
        return INVALID_COUNT;
    }
    let handle = unsafe { args[0].read_unaligned() };
    if handle.xltype & TYPE_MASK != XL_BIG_DATA {
        return INVALID_ASYNC;
    }
    let key = unsafe { handle.value.big_data.data as usize };
    let completion = asynchronous().lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&key).cloned();
    let Some(completion) = completion else {
        return INVALID_ASYNC;
    };
    let mut lock = completion.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    completion
        .async_return_observed
        .store(true, Ordering::Release);
    if lock.is_some() || !completion.active.load(Ordering::Acquire) {
        return INVALID_ASYNC;
    }
    // Async completions are values, never references to another thread's sheet context.
    // A revoked handle never dereferences the supplied result operand.
    let value = unsafe { from_oper(args[1], &SheetMap::default(), None) };
    *lock = Some(value);
    completion.ready.notify_one();
    // Excel20527 clears all result bytes on successful completion, including
    // an operand initially containing a number.
    let reply = CallbackReply {
        status: SUCCESS,
        write: ResultWrite::ZeroAll,
        refusal: None,
    };
    unsafe { reply.apply(None, result) }
}

/// Permission denials measured on Excel 16.0.20527: Excel's own answers to a worksheet
/// function's callback, not missing host capabilities. The add-in sees the status (and #VALUE!
/// in its result operand); the formula keeps the add-in's result and is never a refusal.
///
/// | callback | normal | `#` | `$` | evidence |
/// |---|---|---|---|---|
/// | 237 xlfVolatile, 186 GET.WORKSPACE | 2 | served | 2 | X5 matrix, x13 |
/// | 257 EVALUATE | served | served | 128 | X5, x13 |
/// | 32890 MESSAGE | 2 | served (FALSE in a formula, TRUE in lifecycle) | 128 | X5, x13, X3 xlw |
/// | other commands (`0x8000`, ECHO 32909) | 2 | refused: Excel runs them | 128 | x13 |
/// | 255 xlUDF | served | served or refused (cached-read change) | 32 | x13 |
/// | 88 SET.NAME | 2 | served | 2 | x13 |
/// | 16391 xlGetInst | 32 | 32 | 32 | x13 (also 32 in xlAutoOpen) |
///
/// 379 RTD from a `$` function on a calculation thread answers 32 and the function runs again
/// on the owner's thread, where it is served (rtd1 G, dc-8lrg4).
///
/// Still refused from `$` because Excel's answer is unmeasured or not modelled: 16401 event
/// registration (Excel: 0), 149 REGISTER, 201 UNREGISTER (see `run`).
fn measured_denial(frame: &Frame<'_>, function: i32) -> Option<i32> {
    if function == XL_GET_INST {
        return Some(FAILED);
    }
    // Excel (rtd1 G, 2026-12-10): xlfRtd on a calculation thread answers xlretFailed (32) and
    // the function is called again on the main thread (dc-8lrg4; the pool call reruns it).
    if function == XLF_RTD && frame.state.borrow().calculation_thread {
        frame.state.borrow_mut().rtd_refused_on_calculation_thread = true;
        return Some(FAILED);
    }
    let signature = frame.signature.as_ref()?;
    let (macro_equivalent, thread_safe) = (signature.macro_equivalent, signature.thread_safe);
    match function {
        XLF_VOLATILE if !macro_equivalent => Some(INVALID_FUNCTION),
        f if is_information(f) && !macro_equivalent => Some(INVALID_FUNCTION),
        XLF_EVALUATE if thread_safe => Some(NOT_THREAD_SAFE),
        XLF_ACTIVE_CELL if !macro_equivalent && !thread_safe => Some(INVALID_FUNCTION),
        f if f & XL_COMMAND != 0 && thread_safe => Some(NOT_THREAD_SAFE),
        f if f & XL_COMMAND != 0 && !macro_equivalent => Some(INVALID_FUNCTION),
        XL_UDF if thread_safe => Some(FAILED),
        XLF_SET_NAME if !macro_equivalent => Some(INVALID_FUNCTION),
        _ => None,
    }
}

/// [`calc_xll_values::leads_nowhere`] for a call from this frame.
fn measured_value(frame: &Frame<'_>, function: i32, args: &[*mut XlOper12]) -> Option<Result<CalcValue, i32>> {
    if !calc_xll_values::may_lead_nowhere(function) {
        return None;
    }
    // Excel takes only the sheet's number from it, and an add-in may leave its table unset (xlOil does).
    if function == XL_SHEET_NM && args.iter().any(|own| unsafe { std::ptr::read_unaligned(*own) }.xltype & TYPE_MASK == XL_REF) {
        return None;
    }
    let state = frame.state.borrow();
    let sheet = current_sheet(&frame.context);
    let operands = args.iter().map(|own| unsafe { from_oper(*own, &state.sheets, sheet) }.ok()).collect::<Option<Vec<_>>>()?;
    let is_open = |book: &str| {
        let held = format!("[{}]", book.to_lowercase());
        state.sheet_names.values().any(|name| name.to_lowercase().starts_with(&held))
    };
    calc_xll_values::leads_nowhere(function, &operands, frame.signature.as_ref(), frame.kind == FrameKind::Macro, is_open)
}

/// Whether `xlUDF` is called with one of the names that only DNA Calc has ([`calc_func::exploring_function`]). A function
/// that runs on several threads may call these.
fn asks_purpose(args: &[*mut XlOper12]) -> bool {
    let name = args.first().and_then(|own| unsafe { from_oper(*own, &Default::default(), None) }.ok());
    name.and_then(|name| text(&name).ok()).is_some_and(|name| calc_func::is_exploring_function(&name))
}

/// The reply to one callback inside a frame (xlfCall and REGISTER.ID excepted, `call.rs`).
unsafe fn answer(
    frame: &mut Frame<'_>,
    function: i32,
    args: &[*mut XlOper12],
    no_result: bool,
) -> CallbackReply {
    if let Some(status) = measured_denial(frame, function).filter(|_| function != XL_UDF || !asks_purpose(args)) {
        return CallbackReply::status(status);
    }
    // Excel takes no operand of another type, such as a flow operand.
    let known = |own: &*mut XlOper12| {
        let kind = unsafe { std::ptr::read_unaligned(*own) }.xltype & TYPE_MASK;
        matches!(kind, XL_NUM | XL_STR | XL_BOOL | XL_REF | XL_ERR | XL_MULTI | XL_MISSING | XL_NIL | XL_SREF | XL_INT | XL_BIG_DATA)
    };
    if function != XL_FREE_FN && !args.iter().all(known) {
        return CallbackReply { write: ResultWrite::Error(15), ..CallbackReply::status(INVALID_OPER) };
    }
    if calc_xll_values::too_many_arguments(function, args.len()) {
        return CallbackReply { write: ResultWrite::Error(15), ..CallbackReply::status(INVALID_COUNT) };
    }
    if let Some(value) = measured_value(frame, function, args) {
        return match value {
            Err(status) => CallbackReply { write: ResultWrite::Error(15), ..CallbackReply::status(status) },
            Ok(_) if no_result => CallbackReply::status(SUCCESS),
            Ok(value) => match unsafe { publish(frame, function, args, &value) } {
                Ok(oper) => CallbackReply::operand(oper),
                Err(why) => CallbackReply::refused(FAILED, why),
            },
        };
    }
    if function == XL_GET_INST_PTR {
        if !args.is_empty() {
            return CallbackReply::status(INVALID_COUNT);
        }
        return CallbackReply::operand(XlOper12 {
            value: XlValue12 {
                big_data: XlBigData {
                    data: crate::sys::process_instance() as *mut u8,
                    byte_count: 0,
                },
            },
            xltype: XL_BIG_DATA,
        });
    }
    if matches!(function, XL_SHEET_ID | XL_SHEET_NM) {
        return unsafe { sheet_callback(frame, function, args) };
    }
    if function == XL_COERCE {
        return unsafe { coerce_callback(frame, args, no_result) };
    }
    match run(frame, function, args) {
        Ok(Some(_)) if no_result => CallbackReply::status(SUCCESS),
        Ok(Some(value)) => match unsafe { publish(frame, function, args, &value) } {
            Ok(oper) => CallbackReply::operand(oper),
            Err(why) => CallbackReply::refused(FAILED, why),
        },
        Ok(None) => CallbackReply::status(SUCCESS),
        // A nested call (xlUDF) whose own attempt got status 64: Excel 16.0.20527 answers the
        // parent's xlUDF with 64 and #VALUE! and enters both again after the producer (x17
        // MyUcParent). The parent's attempt is now unwound too.
        Err((UNCALCED, _)) => {
            frame.uncalced = true;
            CallbackReply::uncalced()
        }
        // One of Excel's commands with too many operands (16.0.20729): the status and #VALUE!.
        Err((INVALID_COUNT, why)) if frame.kind == FrameKind::Macro && function & XL_COMMAND != 0 => CallbackReply {
            write: ResultWrite::Error(15),
            ..CallbackReply::refused(INVALID_COUNT, why)
        },
        Err((code, why)) => CallbackReply::refused(code, why),
    }
}

fn run(
    frame: &mut Frame<'_>,
    function: i32,
    args: &[*mut XlOper12],
) -> Result<Option<CalcValue>, (i32, String)> {
    if function == XL_FREE_FN {
        for &pointer in args {
            unsafe { free_operand(&frame.state, pointer) };
        }
        return Ok(None);
    }
    // Measured denials were answered before `run` (`measured_denial`); what reaches here from a
    // worksheet function is either served or a capability the host does not model.
    if frame.signature.is_some() && function & XL_COMMAND != 0 && function != XLC_MESSAGE {
        // Only `#` entries get here; Excel 16.0.20527 runs ECHO for them (x13: 0, FALSE).
        return Err((
            INVALID_FUNCTION,
            "dc-snz.2: commands from a macro-equivalent worksheet function are not modelled"
                .into(),
        ));
    }
    if frame.signature.as_ref().is_some_and(|s| s.thread_safe) && function == XL_EVENT_REGISTER {
        return Err((
            NOT_THREAD_SAFE,
            "dc-snz.2: event registration from calculation workers is not modelled".into(),
        ));
    }
    if frame.signature.as_ref().is_some_and(|s| s.thread_safe)
        && matches!(function, XLF_REGISTER | XLF_UNREGISTER)
    {
        return Err((
            NOT_THREAD_SAFE,
            format!("callback {function} from a thread-safe function"),
        ));
    }
    let values = {
        let state = frame.state.borrow();
        // In a command a reference without a sheet is on the active one.
        let sheet = if frame.kind == FrameKind::Macro {
            state.workbook.as_ref().and_then(|workbook| workbook.active_sheet()).or(state.active_sheet)
        } else {
            current_sheet(&frame.context)
        };
        args.iter()
            .map(|p| {
                unsafe { from_oper(*p, &state.sheets, sheet) }.map_err(err)
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    let require = |n: usize| {
        if args.len() == n {
            Ok(())
        } else {
            Err((
                INVALID_COUNT,
                format!("callback {function}: expected {n} arguments"),
            ))
        }
    };
    let value = match function {
        XL_SET if frame.kind == FrameKind::Macro => {
            if !(1..=2).contains(&values.len()) {
                return Err((INVALID_COUNT, "xlSet expects a destination and optional value".into()));
            }
            let Some(destination) = values[0].as_reference() else {
                return Err((INVALID_OPER, "xlSet requires a reference destination".into()));
            };
            let (workbook, handler) = {
                let state = frame.state.borrow();
                (state.workbook.clone(), state.xl_set.clone())
            };
            match (workbook, handler) {
                (Some(workbook), _) => workbook.set(destination, values.get(1)),
                (None, Some(handler)) => handler(destination, values.get(1)),
                (None, None) => {
                    return Err((INVALID_FUNCTION, "dc-17spk.17: xlSet has no workbook binding".into()));
                }
            }
            .map_err(|message| (FAILED, message))?;
            CalcValue::logical(true)
        }
        XLC_MESSAGE => {
            // A macro may leave out both operands, and a text in place of the first one fails (Excel 16.0.20729).
            let in_macro = frame.kind == FrameKind::Macro;
            if args.len() > 2 || (args.is_empty() && !in_macro) {
                return Err((INVALID_COUNT, "MESSAGE expects one or two arguments".into()));
            }
            if in_macro && values.first().is_some_and(|show| show.as_text().is_some()) {
                return Err((FAILED, "MESSAGE takes a logical value first".into()));
            }
            let show = values.first().is_some_and(|show| {
                show.as_logical().unwrap_or_else(|| show.as_number().is_some_and(|n| n != 0.))
            });
            let message = if show { values.get(1).map(text).transpose()? } else { None };
            let sink = frame.state.borrow().status.clone();
            if let Some(sink) = sink {
                sink.set_status_bar(message);
            }
            // Excel 16.0.20527 answers FALSE in a `#` function (x13) and TRUE
            // during xlw's xlAutoOpen (X3) and in a macro (16.0.20729).
            CalcValue::logical(matches!(frame.kind, FrameKind::Lifecycle | FrameKind::Macro))
        }
        XLF_ACTIVE_CELL | XLF_SELECTION
            if frame.kind == FrameKind::Macro && frame.state.borrow().looked_at().is_some() =>
        {
            let workbook = frame.state.borrow().looked_at().expect("it was just seen");
            workbook.look(function, &values)?
        }
        XL_DNA_OBJECT => {
            // The program gives an add-in that it unloads the workbook too: closing code takes back what it did there.
            if frame.kind == FrameKind::Entry {
                if frame.signature.as_ref().is_some_and(|own| own.thread_safe) {
                    return Err((NOT_THREAD_SAFE, "dc-4oxcr: a thread-safe function has no object model".into()));
                }
                let answer = frame.state.borrow().function_objects.clone();
                // SAFETY: the guard ends with this statement, before the frame is used again.
                let _lent = unsafe { enter(frame) };
                return answer.and_then(|answer| answer(&values)).map(Some).ok_or_else(|| {
                    (INVALID_FUNCTION, "dc-4oxcr: this program gives worksheet functions no object model".into())
                });
            }
            if !matches!(frame.kind, FrameKind::Macro | FrameKind::Lifecycle) {
                return Err((INVALID_FUNCTION, "dc-4oxcr: an add-in's object model is there in its macros and functions".into()));
            }
            let workbook = frame.state.borrow().workbook.clone().ok_or_else(|| {
                (INVALID_FUNCTION, "dc-4oxcr: xlDnaObject has no workbook binding".into())
            })?;
            workbook.object(&values)
        }
        // An add-in's worksheet functions change nothing of the program.
        ribbon if ribbon == XL_DNA_RIBBON || is_menu_function(ribbon) => {
            if !matches!(frame.kind, FrameKind::Macro | FrameKind::Lifecycle) {
                return Err((INVALID_FUNCTION, "dc-gm23w: an add-in changes the ribbon in its commands and when it opens".into()));
            }
            let state = &mut *frame.state.borrow_mut();
            let own = state.ribbons.entry(crate::native::whole(&frame.origin.path)).or_default();
            let before = own.revision();
            let answer = if ribbon == XL_DNA_RIBBON { own.call(&values)? } else { own.menu(ribbon, &values)? };
            state.ribbon_revision += own.revision() - before;
            answer
        }
        XL_DNA_PANE => {
            let workbook = frame.state.borrow().workbook.clone().filter(|_| matches!(frame.kind, FrameKind::Macro | FrameKind::Lifecycle));
            workbook.ok_or_else(no_panes)?.pane(&values)?
        }
        command if command & XL_COMMAND != 0 && frame.kind == FrameKind::Macro => {
            let workbook = frame.state.borrow().workbook.clone();
            if let Some(workbook) = workbook {
                return workbook.command(command, &values);
            }
            let handler = frame.state.borrow().xlc.clone().ok_or_else(|| {
                (INVALID_FUNCTION, "dc-17spk.17: xlc has no workbook binding".into())
            })?;
            return handler(command, &values);
        }
        command if command & XL_COMMAND != 0 && frame.kind == FrameKind::Lifecycle => {
            let handler = frame.state.borrow().opening.clone();
            if let Some(handler) = handler {
                return handler(command, &values);
            }
            // The program is not ready yet: it takes them once it is.
            if !matches!(command & 0xFFF, 148 | 168 | 227) {
                return Err((INVALID_FUNCTION, format!("callback {command} while an add-in opens")));
            }
            frame.state.borrow_mut().early.push((command, values));
            CalcValue::logical(true)
        }
        XL_GET_NAME => {
            require(0)?;
            CalcValue::text(ExcelText::from_interop_assignment(
                frame.module.path.to_string_lossy().as_ref(),
            ))
        }
        XL_ABORT => {
            // Excel 16.0.20729 takes only a logical value, and FALSE forgets the Escape that it tells of.
            let keep = match values.first().filter(|keep| !keep.is_missing() && !keep.is_empty()) {
                Some(keep) => keep.as_logical().ok_or((INVALID_OPER, "xlAbort takes TRUE or FALSE".to_owned()))?,
                None => true,
            };
            let (workbook, escape) = {
                let state = frame.state.borrow();
                (state.workbook.clone(), state.escape.clone())
            };
            CalcValue::logical(match frame.kind {
                FrameKind::Macro => workbook.is_some_and(|workbook| workbook.interrupted(keep)),
                FrameKind::Entry => escape.is_some_and(|escape| escape(keep)),
                _ => false,
            })
        }
        XLF_DIALOG_BOX if frame.kind == FrameKind::Macro => {
            require(1)?;
            let workbook = frame.state.borrow().workbook.clone();
            let workbook = workbook.ok_or((INVALID_FUNCTION, "dc-yovfx: DIALOG.BOX has no workbook binding".to_owned()))?;
            workbook.dialog(&values[0], &calc_xll_values::OwnNames(&frame.state, |state| &mut state.defined))?
        }
        XL_STACK => {
            require(0)?;
            let (low, high) = crate::sys::stack_limits();
            let current = frame.called_at;
            if !(low..high).contains(&current) {
                return Err(err("cannot establish current stack bounds"));
            }
            // Excel 16.0.20527 answers the caller's raw headroom less 87,119 bytes in every
            // context (main thread, worker, xlAutoOpen; x13 batch): no 64 KiB cap. The host
            // measures here, below the add-in's frame, so it keeps the rest of that reserve.
            CalcValue::number(
                current
                    .saturating_sub(low)
                    .saturating_sub(XL_STACK_RESERVE)
                    .min(i32::MAX as usize) as f64,
            )
        }
        XLF_CALLER => {
            require(0)?;
            // A values-only host (the Formula Explorer) has no calling cell to give: inside a
            // formula the call is refused as needing a workbook, the refusal ROW() gets there
            // (owner policy 2026-11-11, dc-svqh). Outside a formula (xlAutoOpen, a command) the
            // answer is the same in both profiles.
            if frame.state.borrow().values_only && frame.context.is_some() {
                return Err((FAILED, VALUES_ONLY_CALLER.into()));
            }
            match frame.context.as_ref().and_then(|c| c.caller_area()) {
                Some(area) => CalcValue::reference(ReferenceLike::area(area)),
                None => CalcValue::error(WorksheetErrorCode::Ref),
            }
        }
        // On Windows the regional settings are those of Windows itself.
        #[cfg(windows)]
        XLF_GET_WORKSPACE if matches!(values.as_slice(), [item] if item.as_number() == Some(37.)) => {
            crate::international::settings().map_err(err)?
        }
        information if is_information(information) => {
            let state = Rc::clone(&frame.state);
            let workbook = state.borrow().looked_at().filter(|_| frame.context.is_none());
            calc_xll_values::information(function, &values, workbook.as_deref(), frame.context.as_mut().map(|own| &mut **own as _), || {
                let state = state.borrow();
                let live = state.registrations.values().filter(|own| own.uses.get() > 0).map(|own| &own.info);
                live.map(|own| [own.module.to_string_lossy().into_owned(), own.procedure.clone(), own.type_text.clone()]).collect()
            })?
        }
        XL_GET_HWND => {
            require(0)?;
            CalcValue::number(frame.state.borrow().hwnd as f64)
        }
        XL_RUNNING_ON_CLUSTER => {
            require(0)?;
            CalcValue::logical(false)
        }
        XLF_VOLATILE => {
            if args.len() > 1 {
                return Err((
                    INVALID_COUNT,
                    "VOLATILE expects zero or one argument".into(),
                ));
            }
            let volatile = values
                .first()
                .map(|v| {
                    v.as_logical()
                        .unwrap_or(v.as_number().is_some_and(|n| n != 0.))
                })
                .unwrap_or(true);
            if let Some(context) = &mut frame.context {
                context.set_volatile(volatile);
            }
            CalcValue::logical(true)
        }
        XLF_REGISTER => return register(frame, &values).map(Some),
        XL_EVENT_REGISTER => {
            require(2)?;
            let event = values[1]
                .as_number()
                .ok_or_else(|| err("event ID requires a number"))? as i32;
            if !matches!(event, 1 | 2) {
                return Err((INVALID_OPER, "unknown XLL event".into()));
            }
            let key = (frame.origin.handle as usize, event);
            if values[0].is_empty() || values[0].is_missing() {
                frame.state.borrow_mut().events.remove(&key);
            } else {
                let address = frame.module.address(&text(&values[0])?).map_err(err)?;
                frame.state.borrow_mut().events.insert(key, address);
            }
            CalcValue::number(1.)
        }
        XLF_UNREGISTER => {
            require(1)?;
            let id = values[0]
                .as_number()
                .ok_or_else(|| err("UNREGISTER requires a register ID"))?
                as u64;
            let mut state = frame.state.borrow_mut();
            match state.registrations.get(&id) {
                Some(r) if r.uses.get() > 0 => {
                    r.uses.set(r.uses.get() - 1);
                    state.registered_revision += 1;
                    CalcValue::logical(true)
                }
                _ => CalcValue::error(WorksheetErrorCode::Value),
            }
        }
        XLF_SET_NAME => {
            if !(1..=2).contains(&args.len()) {
                return Err((
                    INVALID_COUNT,
                    "SET.NAME expects one or two arguments".into(),
                ));
            }
            // The names of the C API are the add-ins' own: no workbook shows or saves them.
            let key = calc_value::fold_workbook_name(&text(&values[0])?);
            let state = &mut *frame.state.borrow_mut();
            state.names.remove(&key);
            state.defined.remove(&key);
            if let Some(value) = values.get(1).filter(|value| !value.is_missing()) {
                // The register ID of a function makes the name that function's.
                let function = value.as_number().map(|id| id as u64).filter(|id| state.registrations.contains_key(id));
                match function {
                    Some(id) => drop(state.names.insert(key, id)),
                    None => drop(state.defined.insert(key, value.clone())),
                }
            }
            CalcValue::logical(true)
        }
        XLF_REFTEXT => {
            // REFTEXT uses the same ADDRESS kernel and qualifier formatter as
            // worksheet formulas and the COM Range projection.
            require(2)?;
            let Some(reference) = values[0].as_reference() else {
                return Ok(Some(CalcValue::error(WorksheetErrorCode::Value)));
            };
            let [area] = reference.areas() else {
                return Err(err("dc-snz.2: multi-area REFTEXT is not modelled"));
            };
            let style = coerce(values[1].clone(), XL_BOOL)?;
            let name = frame
                .state
                .borrow()
                .sheet_names
                .get(&area.sheet())
                .cloned()
                .ok_or_else(|| err("REFTEXT sheet has no name"))?;
            let qualifier = if let Some((book, sheet)) =
                name.strip_prefix('[').and_then(|s| s.split_once(']'))
            {
                calc_fml::reference::format_workbook_sheet_qualifier(book, sheet)
            } else {
                return Err(err("dc-snz.2: REFTEXT needs a workbook-qualified sheet"));
            };
            let address = |cell: calc_value::CellKey| -> Result<String, (i32, String)> {
                let value = worksheet_value(
                    "ADDRESS",
                    &[
                        CalcValue::number(f64::from(cell.row())),
                        CalcValue::number(f64::from(cell.column())),
                        CalcValue::number(1.),
                        style.clone(),
                    ],
                )
                .map_err(err)?;
                text(&value)
            };
            let mut result = format!("{qualifier}!{}", address(area.first())?);
            if area.first() != area.last() {
                result.push(':');
                result.push_str(&address(area.last())?);
            }
            CalcValue::text(ExcelText::from_interop_assignment(&result))
        }
        XLF_EVALUATE => {
            require(1)?;
            let expression = text(&values[0])?;
            let name = calc_value::fold_workbook_name(&expression);
            let registered = frame.state.borrow().names.get(&name).copied();
            let defined = frame.state.borrow().defined.get(&name).cloned();
            let workbook = match frame.kind {
                FrameKind::Macro => frame.state.borrow().workbook.clone(),
                _ => None,
            };
            if let Some(id) = registered {
                CalcValue::number(id as f64)
            } else if let Some(value) = defined {
                value
            } else if frame.signature.is_some() && calc_xll_values::is_address(&expression) {
                // A function that is macro-equivalent has to name the sheet, as in `!A1`.
                if frame.signature.as_ref().is_some_and(|own| own.macro_equivalent) && !expression.contains('!') {
                    return Ok(Some(CalcValue::error(WorksheetErrorCode::Ref)));
                }
                let context = frame.context.as_mut().ok_or_else(|| err("dc-snz.2: EVALUATE requires an owning formula"))?;
                context.worksheet_function_for("INDIRECT", &values, "dc-snz.2").map_err(err)?
            } else if let Some(workbook) = workbook {
                workbook.evaluate(&expression).map_err(err)?
            } else if let Some(context) = frame.context.as_mut() {
                context
                    .evaluate_constant_expression(&expression, "dc-snz.2")
                    .map_err(err)?
            } else if matches!(frame.kind, FrameKind::Lifecycle | FrameKind::Macro)
                && expression.contains('_')
                && expression.chars().all(|own| own.is_alphanumeric() || own == '_')
            {
                // An add-in that opens or reloads asks whether a name of its own is there already.
                CalcValue::error(WorksheetErrorCode::Name)
            } else {
                return Err(err(
                    "dc-snz.2: EVALUATE expression requires an owning formula invocation",
                ));
            }
        }
        XL_UDF => {
            if args.is_empty() {
                return Err((INVALID_COUNT, "xlUDF requires an ID or name".into()));
            }
            let registration = {
                let state = frame.state.borrow();
                let id = if let Some(id) = values[0].as_number() {
                    Some(id as u64)
                } else {
                    state
                        .names
                        .get(&calc_value::fold_workbook_name(&text(&values[0])?))
                        .copied()
                };
                id.and_then(|id| state.registrations.get(&id).cloned())
            };
            let Some(registration) = registration else {
                let context: Option<&mut dyn UserFunctionContext> = match &mut frame.context {
                    Some(context) => Some(&mut **context),
                    None => None,
                };
                let own = text(&values[0]).ok().and_then(|name| calc_func::exploring_function(&name, &values[1..], context));
                return Ok(Some(own.unwrap_or_else(|| CalcValue::error(WorksheetErrorCode::Name))));
            };
            if registration.uses.get() == 0 {
                return Ok(Some(CalcValue::error(WorksheetErrorCode::Name)));
            }
            if registration.info.macro_type == 2 && frame.signature.is_some() {
                return Err((
                    INVALID_FUNCTION,
                    "dc-snz.2: worksheet functions cannot invoke registered commands".into(),
                ));
            }
            if frame.context.is_some()
                && frame.signature.as_ref().is_some_and(|s| s.macro_equivalent)
                    != registration.info.signature.macro_equivalent
            {
                return Err((INVALID_FUNCTION,
                    "dc-snz.2: nested registered calls that change cached-read mode are not modelled".into()));
            }
            let adapter = crate::native::XllFunction {
                early: false,
                parallel: 1,
                state: frame.state.clone(),
                registration,
                bound: false,
            };
            match &mut frame.context {
                Some(context) => adapter.invoke(&values[1..], Some(&mut **context)),
                None => adapter.invoke(&values[1..], None),
            }
            .map_err(|why| {
                if why == calc_xll_values::UNCALCED_RETURN {
                    (UNCALCED, why)
                } else {
                    err(why)
                }
            })?
        }
        XLF_RTD => {
            if values.len() < 3 {
                return Err((INVALID_COUNT, "RTD needs a ProgID, server and topic".into()));
            }
            let _provider = frame
                .provider
                .ok_or_else(|| err("dc-snz.23: RTD requires an admitted callable identity"))?;
            let context = frame
                .context
                .as_mut()
                .ok_or_else(|| err("dc-snz.23: RTD requires an admitted input view"))?;
            let mut resolved = Vec::with_capacity(values.len());
            for value in &values {
                resolved.push(match value.as_reference() {
                    Some(reference) => context.argument_values_of(reference).map_err(err)?,
                    None => value.clone(),
                });
            }
            // The one rule for both RTD routes (calc_func::read_rtd_call): topics coerce to text
            // as the typed RTD() does (the number 1 and the text "1" are one topic, measured),
            // the owner's connector joins or starts the topic, and the value shows at once, as
            // ConnectData's own while it awaits admission; the read stays uncertified until the
            // owner admits that sequence.
            let read = calc_func::read_rtd_call(&mut **context, &resolved, false).map_err(err)?;
            if let Some(lease) = read.lease {
                frame.rtd_subscriptions.insert(lease);
            }
            read.value
        }
        // Ftab numbers come from the existing file-formula table. Dispatch is through the
        // evaluator's ordinary worksheet route, with its current numeric and read policy.
        other => {
            let name = calc_xll_values::worksheet_name(other & !XL_INTL).ok_or_else(|| {
                (
                    INVALID_FUNCTION,
                    format!("dc-snz.2: unsupported C API callback {other}"),
                )
            })?;
            let (workbook, handler) = match frame.kind {
                FrameKind::Macro => (frame.state.borrow().workbook.clone(), frame.state.borrow().worksheet.clone()),
                _ => (None, None),
            };
            if let Some(context) = frame.context.as_mut() {
                context
                    .worksheet_function_for(name, &values, "dc-snz.2")
                    .map_err(err)?
            } else if let Some(workbook) = workbook {
                workbook.worksheet(name, &values).map_err(err)?
            } else if let Some(handler) = handler {
                handler(name, &values).map_err(err)?
            } else {
                // Lifecycle callbacks still use the ordinary kernel. Without an
                // evaluator there are no cell, workbook, random or clock services.
                worksheet_value(name, &values).map_err(err)?
            }
        }
    };
    Ok(Some(value))
}

/// xlCoerce as Excel 16.0.20527 answers it (x14 operand batch, `x14-operand-cases.json`): the
/// second operand is a mask of acceptable types, not one type. A reference is returned as it
/// is when the mask allows Ref, read otherwise (a multi-area reference reads as #VALUE!); an
/// array is kept when the mask allows Multi, else its top-left element is used; a value whose
/// kind the mask allows is returned unchanged; otherwise the first possible conversion in the
/// order Num, Str, Bool, Int, Multi, Err is taken. Measured failures are status 32 with the
/// source's error (an error value) or #VALUE! (a failed conversion) in the result operand, and
/// never refuse the formula.
unsafe fn coerce_callback(
    frame: &mut Frame<'_>,
    args: &[*mut XlOper12],
    no_result: bool,
) -> CallbackReply {
    if !(1..=2).contains(&args.len()) {
        return CallbackReply::refused(
            INVALID_COUNT,
            "xlCoerce expects one or two arguments".into(),
        );
    }
    let values = {
        let state = frame.state.borrow();
        match args
            .iter()
            .map(|p| unsafe { from_oper(*p, &state.sheets, current_sheet(&frame.context)) })
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(values) => values,
            Err(why) => return CallbackReply::refused(FAILED, why),
        }
    };
    let mask = match values.get(1) {
        None => None,
        Some(kind) => match kind.as_number() {
            Some(n) if n >= 0. && n.fract() == 0. && n <= f64::from(u16::MAX) => Some(n as u32),
            _ => {
                return CallbackReply::refused(
                    FAILED,
                    "dc-snz.2: xlCoerce with a non-numeric type operand is not modelled".into(),
                );
            }
        },
    };
    if mask.is_some_and(|m| {
        m & !(XL_NUM | XL_STR | XL_BOOL | XL_REF | XL_ERR | XL_MULTI | XL_INT) != 0
    }) {
        return CallbackReply::refused(
            FAILED,
            "dc-snz.2: xlCoerce to Missing, Nil, SRef or flow types is not modelled".into(),
        );
    }
    let mut value = values[0].clone();
    if let Some(reference) = value.as_reference() {
        if mask.is_some_and(|m| m & XL_REF != 0) {
            return reply_value(frame, args, value, false, no_result);
        }
        value = if reference.areas().len() > 1 {
            CalcValue::error(WorksheetErrorCode::Value)
        } else {
            let workbook = match frame.kind {
                FrameKind::Macro => frame.state.borrow().looked_at(),
                _ => None,
            };
            let read = match (frame.context.as_mut(), workbook) {
                (Some(context), _) => context.read_reference(reference),
                (None, Some(workbook)) => workbook.read(reference).map(calc_func::ReferenceRead::Value),
                (None, None) => {
                    return CallbackReply::refused(
                        FAILED,
                        "dc-snz.2: xlCoerce reference outside formula".into(),
                    );
                }
            };
            match read {
                Ok(calc_func::ReferenceRead::Value(value)) => value,
                // Status 64: the producer is not calculated yet. The read has asked the engine to
                // evaluate this formula again after it; the add-in must now return. Excel
                // 16.0.20527 writes #VALUE! into the result operand (x17, every row), and nothing
                // is refused.
                Ok(calc_func::ReferenceRead::Pending) => {
                    frame.uncalced = true;
                    return CallbackReply::uncalced();
                }
                Err(why) => return CallbackReply::refused(FAILED, why),
            }
        };
    }
    let Some(mask) = mask else {
        return reply_value(frame, args, value, false, no_result);
    };
    match coerce_mask(value, mask) {
        Ok((value, integer)) => reply_value(frame, args, value, integer, no_result),
        Err(Coerced::Failed(code)) => CallbackReply {
            status: FAILED,
            write: ResultWrite::Error(code),
            refusal: None,
        },
        Err(Coerced::NotModelled(why)) => CallbackReply::refused(FAILED, why),
    }
}
fn reply_value(
    frame: &mut Frame<'_>,
    args: &[*mut XlOper12],
    value: CalcValue,
    integer: bool,
    no_result: bool,
) -> CallbackReply {
    if no_result {
        return CallbackReply::status(SUCCESS);
    }
    if integer {
        return CallbackReply::operand(XlOper12::integer(value.as_number().unwrap_or(0.) as i32));
    }
    match unsafe { publish(frame, XL_COERCE, &args[..1], &value) } {
        Ok(oper) => CallbackReply::operand(oper),
        Err(why) => CallbackReply::refused(FAILED, why),
    }
}
fn register(frame: &mut Frame<'_>, values: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
    if values.len() < 4 {
        return Err((INVALID_COUNT, "xlfRegister requires four arguments".into()));
    }
    if frame.signature.is_some() {
        return Err((
            INVALID_FUNCTION,
            "dc-snz.2: registration from a worksheet function".into(),
        ));
    }
    let module_name = text(&values[0])?;
    let module = Module::loaded(&module_name).map_err(err)?;
    let procedure = if let Some(n) = values[1].as_number() {
        format!("#{}", n as u16)
    } else {
        text(&values[1])?
    };
    // Resolve now, on every registration, including re-registration of an export xlOil rewrites.
    let address = if let Some(n) = values[1].as_number() {
        if !(1. ..=65535.).contains(&n) || n.fract() != 0. {
            return Ok(CalcValue::error(WorksheetErrorCode::Value));
        }
        module.ordinal(n as u16)
    } else {
        module.address(&procedure)
    }
    .map_err(err)?;
    let type_text = text(&values[2])?;
    let name = text(&values[3])?;
    // The SDK's Generic sample writes the macro type as text: "1" for its functions, "2" for its commands.
    let macro_type = values
        .get(5)
        .filter(|value| !value.is_missing() && !value.is_empty())
        .and_then(|value| coerce(value.clone(), XL_NUM).ok()?.as_number())
        .unwrap_or(1.) as i32;
    // Excel-DNA registers its zero-argument commands with an empty type string.
    // This form is only valid for commands. Excel reads its native Boolean return,
    // including a zero value from the .NET 8 wrappers; it is not unconditional success.
    let signature = XllSignature::parse(if type_text.is_empty() && macro_type == 2 {
        "A"
    } else {
        &type_text
    })
    .map_err(err)?;
    if !matches!(macro_type, 0..=2) || (macro_type == 2 && signature.thread_safe) {
        return Ok(CalcValue::error(WorksheetErrorCode::Value));
    }
    let mut state = frame.state.borrow_mut();
    let key = calc_value::fold_workbook_name(&name);
    let existing = state
        .registrations
        .values()
        .find(|r| {
            r.module.handle == module.handle
                && r.info.address == address
                && r.info.type_text == type_text
                && r.info.name == name
                && r.info.macro_type == macro_type
                && r.origin.handle == frame.origin.handle
        })
        .cloned();
    let id = if let Some(existing) = existing {
        existing.uses.set(
            existing
                .uses
                .get()
                .checked_add(1)
                .ok_or_else(|| err("XLL registration use count overflow"))?,
        );
        existing.info.id
    } else {
        let id = state.next_id;
        state.next_id += 1;
        let info = RegistrationInfo {
            id,
            name: name.clone(),
            procedure,
            type_text,
            signature,
            address,
            module: module.path.clone(),
            origin: frame.origin.path.clone(),
            use_count: 1,
            macro_type,
            docs: registration_docs(values),
        };
        let cif = crate::invoke::call_interface(&info.signature);
        state.registrations.insert(
            id,
            Rc::new(Registration {
                info,
                module,
                uses: Cell::new(1),
                origin: frame.origin.clone(),
                cif,
                rtd_on_owner: std::cell::Cell::new(false),
                short: Default::default(),
            }),
        );
        id
    };
    state.names.insert(key, id);
    state.registered_revision += 1;
    Ok(CalcValue::number(id as f64))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The doorbell keeps posting order and leaves names another host owns for that host.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    fn posted_macros_are_taken_in_order_by_their_owner_only() {
        for name in ["zz_a_one", "zz_b_other", "zz_a_two"] {
            let units: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            unsafe { post_macro12(units.as_ptr()) };
        }
        unsafe { post_macro12(std::ptr::null()) };
        assert_eq!(take_macro_posts(|n| n.starts_with("zz_a_")), ["zz_a_one", "zz_a_two"]);
        assert_eq!(take_macro_posts(|n| n.starts_with("zz_a_")), Vec::<String>::new());
        assert_eq!(take_macro_posts(|n| n == "zz_b_other"), ["zz_b_other"]);
    }
    /// Native-only: constructs the owning XLL frame on Windows; command/lifecycle absence
    /// permits a session borrow, while foreign, uncalced and free-only frames refuse.
    #[test]
    fn automation_context_distinguishes_absence_from_an_inadmissible_frame() {
        let host = crate::XllHost::new(0);
        let absent = || -> Result<(), String> { panic!("no worksheet callback expected") };
        assert_eq!(
            try_with_workbook_context(&host.state, |_| absent()).unwrap(),
            None
        );
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let mut frame = Frame::lifecycle(host.state.clone(), module.clone());
        let guard = unsafe { enter(&mut frame) };
        assert_eq!(
            try_with_workbook_context(&host.state, |_| absent()).unwrap(),
            None
        );
        let foreign = crate::XllHost::new(0);
        assert!(try_with_workbook_context(&foreign.state, |_| absent()).is_err());
        drop(guard);
        frame.kind = FrameKind::Entry;
        let guard = unsafe { enter(&mut frame) };
        assert_eq!(
            try_with_workbook_context(&host.state, |_| absent()).unwrap(),
            None
        );
        drop(guard);
        frame.uncalced = true;
        let guard = unsafe { enter(&mut frame) };
        assert!(try_with_workbook_context(&host.state, |_| absent()).is_err());
        drop(guard);
        let mut frame = Frame::free_only(host.state.clone(), module.clone(), module, None);
        let _guard = unsafe { enter(&mut frame) };
        assert!(try_with_workbook_context(&host.state, |_| absent()).is_err());
    }
    fn text_value(text: &str) -> CalcValue {
        CalcValue::text(ExcelText::from_utf16_code_units(
            text.encode_utf16().collect::<Vec<_>>(),
        ))
    }

    /// Native-only: exercises the XLL callback's lifecycle and worksheet entry frames.
    #[test]
    fn message_returns_true_in_lifecycle_and_false_in_a_macro_formula() {
        let host = crate::XllHost::new(0);
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let mut frame = Frame::lifecycle(host.state.clone(), module);
        let mut arena = Arena::new();
        let mut show = XlOper12::boolean(true);
        let mut message = arena.text("Registering library...").unwrap();
        let mut args = [&mut show as *mut XlOper12, &mut message];
        for (kind, expected) in [(FrameKind::Lifecycle, true), (FrameKind::Entry, false)] {
            frame.kind = kind;
            frame.signature = (kind == FrameKind::Entry).then(|| XllSignature::parse("QB#").unwrap());
            let _guard = unsafe { enter(&mut frame) };
            let mut result = XlOper12::default();
            assert_eq!(
                unsafe { dispatch(XLC_MESSAGE, 2, args.as_mut_ptr(), &mut result) },
                SUCCESS
            );
            assert_eq!(result.xltype, XL_BOOL);
            assert_eq!(unsafe { result.value.integer }, i32::from(expected));
        }
        assert!(host.diagnostics().is_empty());
    }

    /// Native-only: a registered macro frame supplies the active sheet for an xlSet SRef.
    #[test]
    fn xl_set_passes_the_typed_operands_and_publishes_the_callback_result() {
        let host = crate::XllHost::new(0);
        let mut ids = calc_value::IdAllocator::<calc_value::SheetId>::new();
        let sheet = ids.issue().unwrap();
        host.set_sheet(sheet, "[Book1]Sheet1".into(), true);
        // The workbook bound first (DNA Calc's start workbook) hands the callbacks on to the one
        // bound last (Classic's): the later handler replaces the earlier one.
        host.set_xl_set_handler(Rc::new(|_, _| panic!("the replaced handler was called"))).unwrap();
        let calls = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = calls.clone();
        host.set_xl_set_handler(Rc::new(move |destination, source| {
            observed
                .borrow_mut()
                .push((destination.clone(), source.cloned()));
            if source.and_then(CalcValue::as_number) == Some(5.0) {
                return Err("write refused by workbook".into());
            }
            Ok(())
        }))
        .unwrap();
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let mut frame = Frame::lifecycle(host.state.clone(), module);
        frame.kind = FrameKind::Macro;
        let _guard = unsafe { enter(&mut frame) };
        let mut target = XlOper12 {
            xltype: XL_SREF,
            value: XlValue12 {
                single_reference: XlSRef12 {
                    count: 1,
                    rectangle: XlRef12 {
                        row_first: 1,
                        row_last: 1,
                        col_first: 1,
                        col_last: 1,
                    },
                },
            },
        };
        let mut value = XlOper12::number(3.75);
        let mut args = [&mut target as *mut XlOper12, &mut value];
        let mut result = XlOper12::default();
        assert_eq!(
            unsafe { dispatch(XL_SET, 2, args.as_mut_ptr(), &mut result) },
            SUCCESS
        );
        assert_eq!(
            (result.xltype, unsafe { result.value.integer }),
            (XL_BOOL, 1)
        );
        assert_eq!(
            unsafe { dispatch(XL_SET, 1, args.as_mut_ptr(), &mut result) },
            SUCCESS
        );
        assert_eq!(
            (result.xltype, unsafe { result.value.integer }),
            (XL_BOOL, 1)
        );
        value = XlOper12::number(5.0);
        args[1] = &mut value;
        assert_eq!(
            unsafe { dispatch(XL_SET, 2, args.as_mut_ptr(), &mut result) },
            FAILED
        );
        assert_eq!(
            (result.xltype, unsafe { result.value.integer }),
            (XL_ERR, 15)
        );
        let address = ReferenceLike::cell(calc_value::CellKey::new(sheet, 2, 2).unwrap());
        assert_eq!(
            *calls.borrow(),
            [
                (address.clone(), Some(CalcValue::number(3.75))),
                (address.clone(), None),
                (address, Some(CalcValue::number(5.0))),
            ],
        );
    }

    /// Native-only: C2 recorded ECHO's optional Boolean or numeric operand through Excel12.
    #[test]
    fn macro_xlc_preserves_the_callback_word_and_result_operand() {
        const ECHO: i32 = XL_COMMAND | 141;
        let host = crate::XllHost::new(0);
        let updating = Rc::new(std::cell::Cell::new(true));
        let observed = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = updating.clone();
        let calls = observed.clone();
        host.set_xlc_handler(Rc::new(move |function, operands| {
            let on = match operands {
                [] => !recorded.get(),
                [value] => value.as_logical().unwrap_or_else(|| value.as_number().unwrap() != 0.0),
                _ => panic!("ECHO takes at most one operand"),
            };
            calls.borrow_mut().push(function);
            recorded.set(on);
            Ok(Some(CalcValue::logical(true)))
        }))
        .unwrap();
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let mut frame = Frame::lifecycle(host.state.clone(), module);
        frame.kind = FrameKind::Macro;
        let _guard = unsafe { enter(&mut frame) };
        let cases = [
            (ECHO, None, false),
            (ECHO, None, true),
            (ECHO, Some(XlOper12::number(0.0)), false),
            (ECHO, Some(XlOper12::number(1.0)), true),
            (ECHO | XL_PROMPT, Some(XlOper12::boolean(true)), true),
        ];
        let mut actual = Vec::new();
        for (function, operand, _) in cases {
            let mut arg = operand.unwrap_or_default();
            let mut arguments = [&mut arg as *mut XlOper12];
            let mut result = XlOper12::default();
            let status = unsafe {
                dispatch(function, i32::from(operand.is_some()), arguments.as_mut_ptr(), &mut result)
            };
            actual.push((status, result.xltype, unsafe { result.value.integer }, updating.get()));
        }
        assert_eq!(actual, cases.map(|(_, _, after)| (SUCCESS, XL_BOOL, 1, after)));
        assert_eq!(*observed.borrow(), cases.map(|(function, _, _)| function));
    }

    /// Native-only (shares the module's native tests): the documentation arguments of xlfRegister
    /// (argument names, category, shortcut, help topic, function help and one help per argument)
    /// reach the registration and its descriptor; an add-in that leaves them out gets arg1, arg2.
    #[test]
    fn xlf_register_documentation_becomes_the_descriptor() {
        let values = vec![
            text_value("Add.xll"),
            text_value("MyAdd"),
            text_value("BBB"),
            text_value("MyAdd"),
            text_value("first, second"),
            CalcValue::number(1.),
            text_value("My math"),
            CalcValue::missing(),
            text_value("help.chm!1"),
            text_value("Adds two numbers."),
            text_value("The first number."),
            text_value("The second number.#"),
        ];
        let docs = registration_docs(&values);
        assert_eq!(docs.argument_names, ["first", "second"]);
        assert_eq!(
            (docs.category.as_str(), docs.shortcut.as_str()),
            ("My math", "")
        );
        assert_eq!(docs.help_topic, "help.chm!1");
        assert_eq!(docs.function_help, "Adds two numbers.");
        assert_eq!(
            docs.argument_help,
            ["The first number.", "The second number."]
        );
        let info = |docs| RegistrationInfo {
            id: 1,
            name: "MyAdd".into(),
            procedure: "MyAdd".into(),
            type_text: "BBB".into(),
            signature: XllSignature::parse("BBB$").unwrap(),
            address: 0,
            module: std::path::PathBuf::from("Add.xll"),
            origin: std::path::PathBuf::from("Add.xll"),
            use_count: 1,
            macro_type: 1,
            docs,
        };
        let descriptor = info(docs).descriptor();
        assert_eq!(descriptor.signature(), "MyAdd(first, second)");
        assert_eq!(descriptor.parameters[1].description, "The second number.");
        assert_eq!(
            (descriptor.origin.as_str(), descriptor.category.as_str()),
            ("xll Add.xll", "My math")
        );
        assert!(descriptor.thread_safe && !descriptor.volatile && !descriptor.asynchronous);
        // Left out, or only the names: the other fields are empty and unnamed arguments are numbered.
        let bare = info(registration_docs(&values[..4])).descriptor();
        assert_eq!(bare.signature(), "MyAdd(arg1, arg2)");
        assert_eq!(
            (bare.description.as_str(), bare.category.as_str()),
            ("", "")
        );
        let hidden = RegistrationInfo { macro_type: 0, ..info(registration_docs(&values[..4])) };
        assert!(hidden.descriptor().hidden && !bare.hidden, "macro type 0 is a hidden function");
        let partial = info(registration_docs(&values[..5])).descriptor();
        assert_eq!(partial.signature(), "MyAdd(first, second)");
        // A category given as a number is kept as written.
        let numbered = registration_docs(&[
            text_value("m"),
            text_value("p"),
            text_value("B"),
            text_value("f"),
            CalcValue::missing(),
            CalcValue::number(1.),
            CalcValue::number(14.),
        ]);
        assert_eq!(numbered.category, "14");
    }

    /// Native-only: constructs native module leases and the same callable projection
    /// used by the P08 XPure DLL; no permission is inferred from a `$` registration.
    #[test]
    fn p08_early_execution_requires_an_explicit_compatible_registration_grant() {
        let host = crate::native::XllHost::new(0);
        let module = Module::loaded(if cfg!(windows) { "kernel32.dll" } else if cfg!(target_os = "macos") { "libSystem.B.dylib" } else { "libc.so.6" }).unwrap();
        for (signature, allowed) in [
            ("BB$", true),
            ("BB", false),
            ("BB$!", false),
            ("QQ#", false),
        ] {
            let registration = Rc::new(Registration {
                info: RegistrationInfo {
                    id: 1,
                    name: "XPure".into(),
                    procedure: "XPure".into(),
                    type_text: signature.into(),
                    signature: XllSignature::parse(signature).unwrap(),
                    address: 0,
                    module: module.path.clone(),
                    origin: module.path.clone(),
                    use_count: 1,
                    macro_type: 1,
                    docs: Default::default(),
                },
                module: module.clone(),
                origin: module.clone(),
                uses: std::cell::Cell::new(1),
                cif: libffi::middle::Cif::new([], libffi::middle::Type::void()),
                rtd_on_owner: std::cell::Cell::new(false),
                short: Default::default(),
            });
            host.state
                .borrow_mut()
                .registrations
                .insert(1, registration);
            host.state
                .borrow_mut()
                .names
                .insert(calc_value::fold_workbook_name("XPure"), 1);
            let ordinary = host.functions().unwrap();
            assert!(
                !ordinary
                    .bindings()
                    .permits_early_execution(ordinary.bind(None, "XPure").unwrap())
            );
            let granted = host.functions_with_early_execution(&[1]);
            assert_eq!(granted.is_ok(), allowed);
            if let Ok(functions) = granted {
                assert!(
                    functions
                        .bindings()
                        .permits_early_execution(functions.bind(None, "XPure").unwrap())
                );
            }
        }
        assert!(host.functions_with_early_execution(&[99]).is_err());
        let visible = host.state.borrow().registrations.get(&1).unwrap().clone();
        let mut info = visible.info.clone();
        info.id = 2;
        let shadowed = Rc::new(Registration {
            info,
            module: visible.module.clone(),
            origin: visible.origin.clone(),
            uses: std::cell::Cell::new(1),
            cif: libffi::middle::Cif::new([], libffi::middle::Type::void()),
            rtd_on_owner: std::cell::Cell::new(false),
            short: Default::default(),
        });
        host.state
            .borrow_mut()
            .registrations
            .insert(2, shadowed.clone());
        // An identical older registration can become visible again after re-registration.
        assert_eq!(host.active_registration_id("xpure"), Some(1));
        host.state
            .borrow_mut()
            .names
            .insert(calc_value::fold_workbook_name("XPure"), 2);
        assert_eq!(host.active_registration_id("XPure"), Some(2));
        shadowed.uses.set(0);
        assert_eq!(host.active_registration_id("XPure"), None);
    }
    /// Native-only: the same dispatcher the executable exports accepts xlw's packed
    /// argument pointers, operands and result buffer, and reports the real module handle.
    #[test]
    fn packed_callback_coercion_and_instance_handle() {
        let host = crate::XllHost::new(0);
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let mut frame = Frame::lifecycle(host.state.clone(), module);
        let _guard = unsafe { enter(&mut frame) };
        let mut arena = Arena::new();
        let mut bytes = vec![0u8; 97];
        let input = unsafe { bytes.as_mut_ptr().add(1).cast::<XlOper12>() };
        let kind = unsafe { input.add(1) };
        let result = unsafe { input.add(2) };
        let mut pointers = vec![0u8; 2 * std::mem::size_of::<usize>() + 1];
        let args = unsafe { pointers.as_mut_ptr().add(1).cast::<*mut XlOper12>() };
        unsafe {
            input.write_unaligned(arena.text("16.0").unwrap());
            kind.write_unaligned(XlOper12::integer(XL_INT as i32));
            args.write_unaligned(input);
            args.add(1).write_unaligned(kind);
            assert_eq!(dispatch(XL_COERCE, 2, args, result), SUCCESS);
            let value = result.read_unaligned();
            assert_eq!(value.xltype, XL_INT);
            assert_eq!(value.value.integer, 16);
            assert_eq!(dispatch(16403, 0, std::ptr::null(), result), SUCCESS);
            let value = result.read_unaligned();
            assert_eq!(value.xltype, XL_BIG_DATA);
            assert_eq!(value.value.big_data.byte_count, 0);
            assert_eq!(
                value.value.big_data.data,
                crate::sys::process_instance() as *mut u8
            );
        }
        assert!(host.diagnostics().is_empty());
    }
    /// Native-only: xlFree changes the caller's operand as Excel 16.0.20527 does (x13 batch):
    /// the string pointer becomes null, the type xltypeMissing, the rest stays; a second free of
    /// the same operand succeeds and releases nothing.
    #[test]
    fn xl_free_nulls_the_pointer_and_marks_the_operand_missing() {
        let host = crate::XllHost::new(0);
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let mut frame = Frame::lifecycle(host.state.clone(), module);
        let _guard = unsafe { enter(&mut frame) };
        let mut result = XlOper12::default();
        unsafe {
            assert_eq!(
                dispatch(XL_GET_NAME, 0, std::ptr::null(), &mut result),
                SUCCESS
            );
        }
        assert_eq!(result.xltype, XL_STR);
        assert_eq!(host.live_callback_allocations(), 1);
        let before: [u8; 24] = unsafe { result.value.storage };
        let mut args = [&mut result as *mut XlOper12];
        for _ in 0..2 {
            assert_eq!(
                unsafe { dispatch(XL_FREE_FN, 1, args.as_mut_ptr(), std::ptr::null_mut()) },
                SUCCESS
            );
            let after: [u8; 24] = unsafe { result.value.storage };
            assert_eq!(after[..8], [0; 8]);
            assert_eq!(after[8..], before[8..]);
            assert_eq!(result.xltype, XL_MISSING);
            assert_eq!(host.live_callback_allocations(), 0);
        }
        // A number keeps its bits and becomes Missing too.
        let mut number = XlOper12::number(42.);
        let mut args = [&mut number as *mut XlOper12];
        assert_eq!(
            unsafe { dispatch(XL_FREE_FN, 1, args.as_mut_ptr(), std::ptr::null_mut()) },
            SUCCESS
        );
        assert_eq!(
            (number.xltype, unsafe { number.value.number }),
            (XL_MISSING, 42.)
        );
        assert!(host.diagnostics().is_empty());
    }
    /// Native-only: inside xlAutoFree12 only xlFree is served; any other callback fails with a
    /// typed refusal, because Excel 16.0.20527 terminated there (x13 MyFreeFrame(2)).
    #[test]
    fn free_only_frame_serves_only_xl_free() {
        let host = crate::XllHost::new(0);
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let mut frame = Frame::free_only(host.state.clone(), module.clone(), module, None);
        let _guard = unsafe { enter(&mut frame) };
        let mut nothing = XlOper12::default();
        let mut args = [&mut nothing as *mut XlOper12];
        assert_eq!(
            unsafe { dispatch(XL_FREE_FN, 1, args.as_mut_ptr(), std::ptr::null_mut()) },
            SUCCESS
        );
        assert!(host.diagnostics().is_empty());
        let mut result = XlOper12::default();
        assert_eq!(
            unsafe { dispatch(XL_STACK, 0, std::ptr::null(), &mut result) },
            FAILED
        );
        assert_eq!(result.xltype, XL_ERR);
        assert_eq!(host.diagnostics().len(), 1);
        assert!(host.diagnostics()[0].starts_with("dc-6332.13:"));
    }
    /// Native-only: a measured denial answers Excel's status and writes #VALUE! into the result
    /// operand (x13: every failed 2/32/128 row), without refusing; xlGetInst answers 32.
    #[test]
    fn measured_denials_write_value_error_without_refusing() {
        let host = crate::XllHost::new(0);
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let mut frame = Frame::lifecycle(host.state.clone(), module);
        frame.kind = FrameKind::Entry;
        frame.signature = Some(XllSignature::parse("QB").unwrap());
        let _guard = unsafe { enter(&mut frame) };
        let mut flag = XlOper12::boolean(false);
        let mut args = [&mut flag as *mut XlOper12];
        for (function, count, status) in [
            (XLF_VOLATILE, 1, INVALID_FUNCTION),
            (XLF_SET_NAME, 1, INVALID_FUNCTION),
            (XL_COMMAND | 141, 1, INVALID_FUNCTION),
            (XL_GET_INST, 0, FAILED),
        ] {
            let mut result = XlOper12::number(7.);
            let code = unsafe { dispatch(function, count, args.as_mut_ptr(), &mut result) };
            assert_eq!(code, status, "{function}");
            assert_eq!(
                (result.xltype, unsafe { result.value.integer }),
                (XL_ERR, 15),
                "{function}"
            );
        }
        assert!(host.diagnostics().is_empty());
    }
    fn handle(key: usize) -> XlOper12 {
        XlOper12 {
            value: XlValue12 {
                big_data: XlBigData {
                    data: key as *mut u8,
                    byte_count: 0,
                },
            },
            xltype: XL_BIG_DATA,
        }
    }

    /// Native-only: verifies native async handle lifetime and rejection without an XLL process.
    #[test]
    fn dropped_preparation_invalidates_its_handle_without_reuse() {
        let pending = pending(AnswerBy::AsyncReturn).unwrap();
        let key = pending.key;
        drop(pending);
        let mut h = handle(key);
        let mut value = XlOper12::number(3.);
        assert_eq!(
            unsafe { async_return(&[&mut h, &mut value], std::ptr::null_mut()) },
            INVALID_ASYNC
        );
        let next = super::pending(AnswerBy::AsyncReturn).unwrap();
        assert!(next.key > key);
    }
    /// Native-only: only one background completion is admitted, copied, then invalidated.
    #[test]
    fn duplicate_and_completed_async_handles_are_rejected() {
        let pending = pending(AnswerBy::AsyncReturn).unwrap();
        let key = pending.key;
        let mut h = handle(key);
        let mut value = XlOper12::number(3.);
        assert_eq!(
            unsafe { async_return(&[&mut h, &mut value], std::ptr::null_mut()) },
            SUCCESS
        );
        assert_eq!(
            unsafe { async_return(&[&mut h, &mut value], std::ptr::null_mut()) },
            INVALID_ASYNC
        );
        assert_eq!(
            wait(key, &pending.completion).unwrap(),
            CalcValue::number(3.)
        );
        assert_eq!(
            unsafe { async_return(&[&mut h, &mut value], std::ptr::null_mut()) },
            INVALID_ASYNC
        );
    }

    /// Native-only: exercises the executable callback route with the operands measured in Excel.
    #[test]
    fn async_return_clears_the_result_operand_and_keeps_the_completion_value() {
        for sentinel in [None, Some(13.25f64)] {
            let mut result_bytes = [0xa5u8; std::mem::size_of::<XlOper12>()];
            let result = result_bytes.as_mut_ptr().cast::<XlOper12>();
            if let Some(value) = sentinel {
                result_bytes[..8].copy_from_slice(&value.to_ne_bytes());
                unsafe { std::ptr::addr_of_mut!((*result).xltype).write_unaligned(XL_NUM) };
            } else {
                result_bytes.fill(0);
            }
            let request = pending(AnswerBy::AsyncReturn).unwrap();
            let mut h = handle(request.key);
            let mut value = XlOper12::number(42.);
            let args = [&mut h as *mut XlOper12, &mut value];
            assert_eq!(
                unsafe { dispatch(XL_ASYNC_RETURN, 2, args.as_ptr(), result) },
                SUCCESS
            );
            assert_eq!(result_bytes, [0; std::mem::size_of::<XlOper12>()]);
            assert_eq!(
                wait(request.key, &request.completion).unwrap(),
                CalcValue::number(42.)
            );
        }
    }

    /// Native-only: revoking an owned handle must retain code while its native task can still run.
    #[test]
    fn cancelled_native_call_keeps_its_module_lease_until_a_late_return() {
        let host = crate::native::XllHost::new(0);
        let program = std::env::current_exe().unwrap();
        let (first, second) = if cfg!(windows) {
            ("kernel32.dll", "ntdll.dll")
        } else if cfg!(target_os = "macos") {
            // The first is unloaded by its path, and a Mac's own libraries are not files on the disk.
            (program.to_str().unwrap(), "libSystem.B.dylib")
        } else {
            ("libc.so.6", "libgcc_s.so.1")
        };
        let module = crate::native::Module::loaded(first).unwrap();
        let origin = crate::native::Module::loaded(second).unwrap();
        host.state.borrow_mut().modules.push(module.clone());
        let registration = Rc::new(Registration {
            info: RegistrationInfo {
                id: 1,
                name: "lease-test".into(),
                procedure: "unused".into(),
                type_text: ">EX".into(),
                signature: XllSignature::parse(">EX").unwrap(),
                address: 0,
                module: module.path.clone(),
                origin: origin.path.clone(),
                use_count: 1,
                macro_type: 1,
                docs: Default::default(),
            },
            module: module.clone(),
            origin,
            uses: std::cell::Cell::new(1),
            cif: libffi::middle::Cif::new([], libffi::middle::Type::void()),
            rtd_on_owner: std::cell::Cell::new(false),
            short: Default::default(),
        });
        let lease = Rc::downgrade(&registration);
        let mut pending = owned_pending(&host.state, &registration, AnswerBy::AsyncReturn).unwrap();
        pending.entered = true;
        let key = pending.key;
        drop(registration);
        drop(pending);
        assert!(lease.upgrade().is_some());
        assert!(
            host.unload(&module.path)
                .unwrap_err()
                .contains("outstanding native async handles")
        );
        assert!(
            host.close()
                .unwrap_err()
                .contains("outstanding native async handles")
        );
        let mut handle = handle(key);
        let mut result = XlOper12::number(42.);
        assert_eq!(
            unsafe { async_return(&[&mut handle, &mut result], std::ptr::null_mut()) },
            INVALID_ASYNC
        );
        assert!(host.take_async_returns().is_empty());
        assert!(lease.upgrade().is_none());
        host.close().unwrap();
    }

    /// Native-only: dc-17spk.16. One command frame on any host serves the C API commands the
    /// add-in loader and an in-process embedder use: xlSheetId, xlSheetNm, xlCoerce, xlFree,
    /// xlcMessage and a worksheet function, with exact statuses and no leaked allocation.
    #[test]
    fn one_command_frame_serves_sheet_coerce_free_message_and_sum() {
        let host = crate::XllHost::new(0);
        let mut ids = calc_value::IdAllocator::<calc_value::SheetId>::new();
        let sheet = ids.issue().unwrap();
        host.set_sheet(sheet, "[Book1]Sheet1".into(), true);
        let module = Module::loaded(std::env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let mut frame = Frame::lifecycle(host.state.clone(), module);
        let _guard = unsafe { enter(&mut frame) };
        let mut arena = Arena::new();
        let call = |function: i32, operands: &mut [XlOper12], result: &mut XlOper12| {
            let mut pointers: Vec<*mut XlOper12> =
                operands.iter_mut().map(|o| o as *mut XlOper12).collect();
            unsafe { dispatch(function, pointers.len() as i32, pointers.as_mut_ptr(), result) }
        };

        let mut id = XlOper12::default();
        assert_eq!(call(XL_SHEET_ID, &mut [arena.text("sheet1").unwrap()], &mut id), SUCCESS);
        assert_eq!(id.xltype, XL_REF);
        assert_eq!(call(XL_SHEET_ID, &mut [arena.text("nowhere").unwrap()], &mut XlOper12::default()), FAILED);
        // dc-xiqbe.2: qualified stored names answer unqualified and case-folded Unicode lookups.
        let other = ids.issue().unwrap();
        host.set_sheet(other, "[Book1]Données".into(), false);
        for wanted in ["[book1]données", "données"] {
            let mut found = XlOper12::default();
            assert_eq!(call(XL_SHEET_ID, &mut [arena.text(wanted).unwrap()], &mut found), SUCCESS, "{wanted}");
            assert_eq!(unsafe { found.value.reference.sheet }, host.state.borrow_mut().sheets.encode(other), "{wanted}");
        }

        // xlOil gives the sheet's number and leaves the rest of the reference unset.
        id.value.reference.table = std::ptr::without_provenance_mut(8);
        let mut name = XlOper12::default();
        assert_eq!(call(XL_SHEET_NM, &mut [id], &mut name), SUCCESS);
        assert_eq!(name.xltype, XL_STR);
        assert_eq!(host.live_callback_allocations(), 1);
        assert_eq!(call(XL_FREE_FN, &mut [name], &mut XlOper12::default()), SUCCESS);
        assert_eq!(host.live_callback_allocations(), 0);

        let mut coerced = XlOper12::default();
        assert_eq!(
            call(XL_COERCE, &mut [arena.text("16.0").unwrap(), XlOper12::integer(XL_INT as i32)], &mut coerced),
            SUCCESS
        );
        assert_eq!((coerced.xltype, unsafe { coerced.value.integer }), (XL_INT, 16));

        let mut message = XlOper12::default();
        let operands = &mut [XlOper12::boolean(true), arena.text("Loading").unwrap()];
        assert_eq!(call(XLC_MESSAGE, operands, &mut message), SUCCESS);
        assert_eq!((message.xltype, unsafe { message.value.integer }), (XL_BOOL, 1));

        let mut sum = XlOper12::default();
        let operands = &mut [XlOper12::number(1.5), XlOper12::number(2.), XlOper12::number(3.)];
        assert_eq!(call(4, operands, &mut sum), SUCCESS);
        assert_eq!((sum.xltype, unsafe { sum.value.number }), (XL_NUM, 6.5));

        assert_eq!(call(XL_COERCE, &mut [], &mut XlOper12::default()), INVALID_COUNT);
        assert_eq!(host.live_callback_allocations(), 0);
        // Only the malformed xlCoerce is refused; every served command left no diagnostic.
        let diagnostics = host.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].contains("xlCoerce expects"));
    }
}

//! The per-call marshalling record (dc-svxa0): what one native call looked like as it crossed
//! the boundary. Off by default; [`crate::XllHost::trace_calls`] turns it on for a bounded number
//! of the most recent calls. It observes the one invocation route, it never changes a call.
use calc_value::CalcValue;
use calc_xll_abi::*;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

/// One native call, in the order things happened.
#[derive(Clone, Debug, PartialEq)]
pub struct CallTrace {
    /// Counts traced calls of this host; later calls have larger numbers.
    pub sequence: u64,
    /// The registration id `xlfRegister` returned.
    pub registration: u64,
    pub name: String,
    pub procedure: String,
    /// The registration's type text, as the add-in gave it.
    pub type_text: String,
    /// The return's type code within `type_text` (`B`, `Q`, `>`...).
    pub result_code: String,
    /// True when the call ran on a calculation worker (a `$` registration), not the owning thread.
    pub worker: bool,
    /// One entry per declared parameter, entered or not (the async handle is not a parameter).
    pub arguments: Vec<ArgumentCrossing>,
    /// The C API calls the add-in made from inside this call, in order (at most [`CALLBACK_LIMIT`]).
    pub callbacks: Vec<CallbackCrossing>,
    /// C API calls beyond the limit, counted and not listed.
    pub callbacks_dropped: u64,
    pub outcome: CallOutcome,
}

/// How many callbacks one call's record lists.
pub const CALLBACK_LIMIT: usize = 64;

/// One argument's way across.
#[derive(Clone, Debug, PartialEq)]
pub struct ArgumentCrossing {
    /// The parameter's type code (`B`, `Q`, `C%`...).
    pub code: String,
    /// The value the caller gave: a reference stays a reference here.
    pub given: CalcValue,
    /// The value handed to native code, after the steps. `None` when preparation stopped at or
    /// before this argument.
    pub passed: Option<CalcValue>,
    /// What crossed: the operand's `xltype` name for an XLOPER12 parameter, the C type otherwise.
    /// Empty when nothing crossed.
    pub wire: String,
    /// What the host did to the given value before it crossed, in order.
    pub steps: Vec<&'static str>,
}

/// One C API call made from inside the native function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallbackCrossing {
    /// The function number given to `Excel12`.
    pub function: i32,
    /// Its name: the worksheet function's spelling, or the C API name (`xlCoerce`, `xlFree`...).
    pub name: String,
    /// How many operands it passed.
    pub count: i32,
    /// The status returned (`xlretSuccess` is 0).
    pub status: i32,
}

/// Who released a returned operand's memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultRelease {
    /// Nothing to release: a by-value return, or static storage of the add-in.
    None,
    /// `xlbitDLLFree`: the host copied the value and called the add-in's `xlAutoFree12`.
    AutoFree12,
    /// `xlbitXLFree`: the host freed memory it had allocated in a callback.
    XlFree,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CallOutcome {
    /// The function returned and its return became a value.
    Returned {
        /// The returned operand's `xltype` with its ownership bits, or the C type.
        wire: String,
        /// The value as returned, before the worksheet rules for a return.
        returned: CalcValue,
        /// The value the formula got: a non-finite number is `#NUM!`, a missing or nil operand is 0.
        value: CalcValue,
        release: ResultRelease,
    },
    /// Argument preparation answered for the function, which was not entered: Excel's `#VALUE!`
    /// for an argument that does not convert to the declared type.
    NotEntered { argument: usize, value: CalcValue },
    /// The registration is closed or unloaded: `#NAME?` without a call.
    Unavailable { value: CalcValue },
    /// The host refused (a typed refusal naming its owner) or the return could not be read.
    /// `entered` says whether native code ran.
    Refused { entered: bool, why: String },
    /// A callback answered `xlretUncalced`: the attempt's return was discarded and the formula is
    /// evaluated again after its producer.
    Discarded,
    /// An asynchronous function took its handle and returned; the value comes with `xlAsyncReturn`.
    Pending,
}

pub(crate) struct Log {
    capacity: usize,
    next: u64,
    calls: VecDeque<CallTrace>,
}
/// Shared by the owner and its calculation workers, like the callback allocations.
pub(crate) type SharedLog = Arc<Mutex<Log>>;
pub(crate) fn new_log() -> SharedLog {
    Arc::new(Mutex::new(Log {
        capacity: 0,
        next: 1,
        calls: VecDeque::new(),
    }))
}
pub(crate) fn set_capacity(log: &SharedLog, capacity: usize) {
    let mut log = log.lock().unwrap_or_else(|e| e.into_inner());
    log.capacity = capacity;
    while log.calls.len() > capacity {
        log.calls.pop_front();
    }
}
pub(crate) fn enabled(log: &SharedLog) -> bool {
    log.lock().unwrap_or_else(|e| e.into_inner()).capacity > 0
}
pub(crate) fn take(log: &SharedLog) -> Vec<CallTrace> {
    log.lock()
        .unwrap_or_else(|e| e.into_inner())
        .calls
        .drain(..)
        .collect()
}
pub(crate) fn push(log: &SharedLog, mut trace: CallTrace) {
    let mut log = log.lock().unwrap_or_else(|e| e.into_inner());
    if log.capacity == 0 {
        return;
    }
    trace.sequence = log.next;
    log.next += 1;
    while log.calls.len() >= log.capacity {
        log.calls.pop_front();
    }
    log.calls.push_back(trace);
}

/// Whether a type code of the type text is a parameter the caller supplies (the asynchronous
/// handle `X` is the host's).
pub fn is_parameter(kind: XllType) -> bool {
    kind != XllType::AsyncHandle
}

/// The type code as registration type text spells it.
pub fn type_code(kind: XllType) -> String {
    use XllType::*;
    match kind {
        Boolean => "A",
        Double => "B",
        UShort => "H",
        Short => "I",
        Int => "J",
        DoublePointer => "E",
        BooleanPointer => "L",
        ShortPointer => "M",
        IntPointer => "N",
        CString => "C",
        CountedString => "D",
        CStringInPlace => "F",
        CountedStringInPlace => "G",
        WideString => "C%",
        WideCountedString => "D%",
        WideStringInPlace => "F%",
        WideCountedStringInPlace => "G%",
        Fp => "K",
        Fp12 => "K%",
        Array => "O",
        Array12 => "O%",
        Oper => "P",
        OperReference => "R",
        Oper12 => "Q",
        Oper12Reference => "U",
        AsyncHandle => "X",
        Void => ">",
        InPlace(n) => return n.to_string(),
    }
    .to_owned()
}

/// The C type a non-operand parameter crosses as, in the words of Microsoft's data-type table.
pub fn c_type(kind: XllType) -> &'static str {
    use XllType::*;
    match kind {
        Boolean => "short (0 or 1)",
        Double => "double",
        UShort => "unsigned short",
        Short => "short",
        Int => "int",
        DoublePointer => "double *",
        BooleanPointer | ShortPointer => "short *",
        IntPointer => "int *",
        CString | CStringInPlace => "char * (null-terminated)",
        CountedString | CountedStringInPlace => "unsigned char * (length-counted)",
        WideString | WideStringInPlace => "wchar_t * (null-terminated)",
        WideCountedString | WideCountedStringInPlace => "wchar_t * (length-counted)",
        Fp => "FP *",
        Fp12 => "FP12 *",
        Array | Array12 => "array (three arguments)",
        Oper | OperReference => "XLOPER *",
        Oper12 | Oper12Reference => "XLOPER12 *",
        AsyncHandle => "XLOPER12 * (xltypeBigData handle)",
        Void | InPlace(_) => "void",
    }
}

/// An operand's `xltype` as xlcall.h names it, ownership bits included.
pub fn xltype_name(xltype: u32) -> String {
    let base = match xltype & TYPE_MASK {
        XL_NUM => "xltypeNum".to_owned(),
        XL_STR => "xltypeStr".to_owned(),
        XL_BOOL => "xltypeBool".to_owned(),
        XL_REF => "xltypeRef".to_owned(),
        XL_ERR => "xltypeErr".to_owned(),
        XL_FLOW => "xltypeFlow".to_owned(),
        XL_MULTI => "xltypeMulti".to_owned(),
        XL_MISSING => "xltypeMissing".to_owned(),
        XL_NIL => "xltypeNil".to_owned(),
        XL_SREF => "xltypeSRef".to_owned(),
        XL_INT => "xltypeInt".to_owned(),
        XL_BIG_DATA => "xltypeBigData".to_owned(),
        other => format!("xltype {other:#x}"),
    };
    let mut name = base;
    if xltype & XL_FREE != 0 {
        name.push_str(" | xlbitXLFree");
    }
    if xltype & DLL_FREE != 0 {
        name.push_str(" | xlbitDLLFree");
    }
    name
}

/// The name of a C API function number: the worksheet function's spelling or the C API's own.
pub fn callback_name(function: i32) -> String {
    let special = match function {
        XL_UDF => "xlUDF",
        XL_DNA_OBJECT => "xlDnaObject",
        XL_DNA_PANE => "xlDnaPane",
        XL_DNA_RIBBON => "xlDnaRibbon",
        XL_FREE_FN => "xlFree",
        XL_STACK => "xlStack",
        XL_COERCE => "xlCoerce",
        XL_SET => "xlSet",
        XL_SHEET_ID => "xlSheetId",
        XL_SHEET_NM => "xlSheetNm",
        XL_ABORT => "xlAbort",
        XL_GET_INST => "xlGetInst",
        XL_GET_HWND => "xlGetHwnd",
        XL_GET_NAME => "xlGetName",
        XL_GET_FMLA_INFO => "xlGetFmlaInfo",
        XL_ASYNC_RETURN => "xlAsyncReturn",
        XL_EVENT_REGISTER => "xlEventRegister",
        XL_RUNNING_ON_CLUSTER => "xlRunningOnCluster",
        XL_GET_INST_PTR => "xlGetInstPtr",
        _ => "",
    };
    if !special.is_empty() {
        return special.to_owned();
    }
    let bare = function & !(XL_COMMAND | XL_SPECIAL | XL_INTL | XL_PROMPT);
    if function & XL_COMMAND != 0 {
        return format!("command {bare}");
    }
    match calc_xll_values::worksheet_name(bare) {
        Some(name) => name.to_owned(),
        None => format!("function {bare}"),
    }
}

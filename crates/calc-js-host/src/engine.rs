use crate::{FunctionSpec, FunctionsMetadata};
use calc_value::CalcValue;
use std::{fmt, time::Duration};

/// Limits applied to module evaluation and to each synchronous invocation.
#[derive(Clone, Copy, Debug)]
pub struct ExecLimits {
    pub time: Duration,
    /// Ceiling for the add-in's entire JavaScript heap, including its retained state.
    pub heap_bytes: usize,
}

impl Default for ExecLimits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(1),
            heap_bytes: 32 * 1024 * 1024,
        }
    }
}

/// Argument already prepared from worksheet metadata, including repeated inputs.
#[derive(Debug)]
pub enum JsArgument {
    Value(CalcValue),
    Repeating(Vec<CalcValue>),
}

/// Values supplied in the final, implicit `CustomFunctions.Invocation` argument.
#[derive(Clone, Debug, Default)]
pub struct JsInvocation {
    pub function_name: String,
    pub address: Option<String>,
    /// One entry per formula argument. Non-reference arguments have no address.
    pub parameter_addresses: Option<Vec<Option<String>>>,
}

/// One isolated JavaScript runtime for one loaded add-in.
///
/// The callable adapter owns worksheet policy, reference reads, and registration. Backends own
/// guest execution, its limits, and conversion between guest values and prepared worksheet values.
/// An engine that runs a script's jobs between calls also takes functions that return a Promise: it starts
/// them with `invoke_async` and hands their results over later in `take_settled`. The other engines keep the
/// defaults. A streaming function is started the same way: its request stays open and settles once for every
/// value, until it is cancelled.
pub trait JsEngine: fmt::Debug {
    fn load_module(&mut self, id: &str, source: &str) -> Result<(), JsHostError>;
    fn register_functions(&mut self, metadata: &FunctionsMetadata) -> Result<(), JsHostError>;
    fn invoke_sync(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
    ) -> Result<CalcValue, JsHostError>;
    /// Whether [`Self::invoke_async`] can wait for a Promise.
    fn waits_for_promises(&self) -> bool {
        false
    }
    /// Call a function whose Promise may settle after this returns. `request` names the call from then on.
    fn invoke_async(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
        _request: u64,
    ) -> Result<JsStart, JsHostError> {
        self.invoke_sync(spec, arguments, invocation).map(JsStart::Value)
    }
    /// The Promises that settled since the last time, each once, and the new values of streaming functions.
    fn take_settled(&mut self) -> Vec<JsSettled> {
        Vec::new()
    }
    /// Nobody waits for this request any more: its result is dropped, and a cancelable function is told.
    fn cancel(&mut self, _request: u64) {}
}

/// What a function gave at once.
#[derive(Debug, PartialEq)]
pub enum JsStart {
    Value(CalcValue),
    /// A Promise that has not settled.
    Pending,
}

/// The end of a call that [`JsEngine::invoke_async`] left pending.
#[derive(Debug, PartialEq)]
pub struct JsSettled {
    pub request: u64,
    pub result: Result<CalcValue, JsHostError>,
}

/// Registration and execution failures. Worksheet errors themselves are returned as values.
#[derive(Debug, PartialEq, Eq)]
pub enum JsHostError {
    Metadata(String),
    Registration(String),
    Execution(String),
    Timeout,
    Deferred {
        reason: &'static str,
        owner: &'static str,
    },
}

impl fmt::Display for JsHostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Metadata(message) => write!(f, "custom function metadata: {message}"),
            Self::Registration(message) => write!(f, "custom function registration: {message}"),
            Self::Execution(message) => write!(f, "custom function execution: {message}"),
            Self::Timeout => f.write_str("custom function execution time limit exceeded"),
            Self::Deferred { reason, owner } => write!(f, "{reason} ({owner})"),
        }
    }
}

impl std::error::Error for JsHostError {}

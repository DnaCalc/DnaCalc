//! Engine-neutral user-function traits. CalcFml owns callable registration and binding.

use crate::value::{CalcValue, CellKey, ReferenceLike};
use std::{any::Any, fmt, rc::Rc};

/// Provider key for the host-owned built-in real-time-data route.
pub use calc_catalogue::unheld::RTD_PROVIDER;

/// The ProgID of the topics that hold the values of an add-in's streaming functions. No server has it: the
/// connector gives such a topic to the function's own call alone, which does not declare it.
pub const ADDIN_STREAM_PROVIDER: &str = "dnacalc.stream";

/// Neutral callable identity; CalcFml alone allocates tables, slots and generations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UserCallableIdentity {
    /// Callable registration table identity.
    pub table: u64,
    /// Slot in the registration table.
    pub slot: u32,
    /// Generation that distinguishes successive occupants of the slot.
    pub generation: u64,
}
/// Excel's identity of one real-time-data topic: the server's ProgID, the (local) server name and
/// the topic strings, 1 to 253 of them. Every cell that asks for the same arguments shares one
/// topic. Measured in Excel 16.0 (2026-11-08, dc-snz.23.4, codex-runs/rtd1/measure): the ProgID
/// compares without regard to case; an omitted server and an empty one are one; topic strings
/// compare exactly, case and spaces included, after text coercion (the number 1 and the text
/// "1", TRUE and "TRUE", `0.1+0.2` and "0.3" are one topic); two strings and one are two topics;
/// a typed `=RTD()` and an XLL's `xlfRtd` with equal arguments are one topic. The ProgID's case
/// is folded for ASCII only; the measurement did not reach other letters.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TopicKey {
    /// ASCII-lowercase programmatic identifier of the RTD server.
    pub progid: String,
    /// Server string, with an empty string for an omitted server.
    pub server: String,
    /// Ordered topic strings, compared exactly.
    pub strings: Vec<String>,
}
impl TopicKey {
    /// Create a topic key, folding only the ProgID's ASCII case.
    pub fn new(progid: &str, server: &str, strings: &[String]) -> Self {
        TopicKey {
            progid: progid.to_ascii_lowercase(),
            server: server.to_owned(),
            strings: strings.to_vec(),
        }
    }
}
/// The most topic strings a call can carry: a worksheet function takes 255 arguments, two of
/// them the ProgID and the server.
pub const MAX_TOPIC_STRINGS: usize = 253;

/// What the one RTD rule ([`read_rtd_call`]) answered: the value the call shows and the lease of
/// the connection it read (`None` when it read none: an error argument).
#[derive(Clone, Debug, PartialEq)]
pub struct RtdCallRead {
    /// Worksheet value observed by the caller.
    pub value: CalcValue,
    /// Connection read by the call, if it reached a topic.
    pub lease: Option<RtdLease>,
}

/// What `RTD(progid, server, topic1, ...)` asks for, by the one argument rule ([`rtd_arguments`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RtdArguments {
    /// The call shows this value and looks for no server.
    Shown(CalcValue),
    /// The argument at this index has no modelled answer: an array, a reference of more than one
    /// cell or a number with no modelled text.
    NotModelled(usize, &'static str),
    /// The topic the call reads, with the server string it names (empty when omitted).
    Topic(TopicKey),
}

/// The one argument rule of RTD, which every route reads before it looks for a server: the
/// built-in function with an owner connector, the one without (the browser, a judged call) and an
/// add-in's `xlfRtd`. Each argument is a value, a reference of one cell already read; an empty
/// cell or an omitted argument is empty text. More than 253 topic strings are #VALUE!. Then the
/// first error argument in argument order is the result, unless an array (or a reference of more
/// than one cell) comes before it, which is not modelled; a LAMBDA counts as the error #VALUE!
/// there, as it is wherever a value is read, not as its #CALC! core. Every argument is then
/// coerced to text as CONCAT coerces it, since a topic is strings (measured in Excel 16.0,
/// dc-snz.23.4: the number 1 and the text "1", TRUE and "TRUE" are one topic).
pub(crate) fn rtd_arguments(values: &[CalcValue]) -> RtdArguments {
    use crate::coerce::Stop;
    use crate::value::{CoreRef, WorksheetErrorCode};
    if values.len().saturating_sub(2) > MAX_TOPIC_STRINGS {
        return RtdArguments::Shown(CalcValue::error(WorksheetErrorCode::Value));
    }
    for (index, value) in values.iter().enumerate() {
        match value.core_ref() {
            CoreRef::Array(_) | CoreRef::Reference(_) => {
                return RtdArguments::NotModelled(index, "RTD over an array argument");
            }
            // An error argument, or a LAMBDA (whose core is #CALC!), read as a value reads it:
            // the error itself, and #VALUE! for the LAMBDA.
            CoreRef::Error(_) => {
                if let Err(Stop::Error(code)) = crate::coerce::text(value) {
                    return RtdArguments::Shown(CalcValue::error(code));
                }
            }
            _ => {}
        }
    }
    let mut texts = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        match crate::coerce::text(value) {
            Ok(units) => texts.push(String::from_utf16_lossy(&units)),
            Err(Stop::Error(code)) => return RtdArguments::Shown(CalcValue::error(code)),
            Err(Stop::NotModelled) => {
                return RtdArguments::NotModelled(index, "RTD over a number without modelled text");
            }
        }
    }
    let text = |index: usize| texts.get(index).map_or("", String::as_str);
    let strings = texts.get(2..).unwrap_or_default();
    RtdArguments::Topic(TopicKey::new(text(0), text(1), strings))
}

/// The one rule for `RTD(progid, server, topic1, ...)` where an owner connector can start a
/// server, shared by the typed worksheet function and an add-in's `xlfRtd` callback (the caller
/// resolves references first): the arguments are read by [`rtd_arguments`], and the topic is read
/// through [`UserFunctionContext::read_topic`], so one admission service decides what is one topic
/// and what a read shows. An empty RTD value shows as zero; no server for the ProgID shows `#N/A`.
/// A named (remote) server is a typed refusal: the connector starts local servers only, and a
/// remote one would be reached over DCOM, which no host here models.
pub fn read_rtd_call(
    context: &mut dyn UserFunctionContext,
    values: &[CalcValue],
    declared: bool,
) -> Result<RtdCallRead, String> {
    use crate::value::WorksheetErrorCode;
    let shown = |value| RtdCallRead { value, lease: None };
    if values.len() < 3 {
        return Err(context.refuse_by("RTD without a ProgID, a server and a topic", "dc-snz.23"));
    }
    let topic = match rtd_arguments(values) {
        RtdArguments::Shown(value) => return Ok(shown(value)),
        RtdArguments::NotModelled(_, why) => return Err(context.refuse_by(why, "dc-snz.23")),
        RtdArguments::Topic(topic) => topic,
    };
    if !topic.server.is_empty() {
        return Err(context.refuse_by("RTD from a named (remote) server", "dc-snz.23"));
    }
    match context.read_topic(&topic, declared) {
        Ok(seen) => Ok(RtdCallRead {
            value: match seen.value {
                // Excel shows an empty RTD value as zero.
                Some((_, value)) if value.is_empty() => CalcValue::number(0.0),
                Some((_, value)) => value,
                None => CalcValue::error(WorksheetErrorCode::NA),
            },
            lease: Some(seen.lease),
        }),
        // No server could be started for the ProgID (or it failed): Excel's #N/A.
        Err(why) if why.starts_with(RTD_CONNECT_FAILED) => {
            Ok(shown(CalcValue::error(WorksheetErrorCode::NA)))
        }
        Err(why) => Err(why),
    }
}

/// One connection incarnation of a topic: a new lease each time the topic is connected anew. A
/// lease is never reused, so a value of an old incarnation cannot reach a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RtdLease(pub u64);
/// The admitted state of one topic: its lease, the sequence of its latest value and the value.
#[derive(Clone, Debug, PartialEq)]
pub struct RtdEntry {
    /// Connection incarnation associated with this entry.
    pub lease: RtdLease,
    /// Sequence number of the admitted value.
    pub sequence: u64,
    /// Latest admitted worksheet value.
    pub value: CalcValue,
}
/// What a result read of a topic: the lease the reader asked for and the sequence it saw in its
/// cut (0 when the cut held nothing for that lease).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RtdRead {
    /// Topic whose value was requested.
    pub topic: TopicKey,
    /// Connection incarnation requested by the reader.
    pub lease: RtdLease,
    /// Sequence observed in the cut, or zero if no value was present for the lease.
    pub sequence: u64,
}
/// The prefix of the error text when the owner's connector could not connect a topic (no server
/// for the ProgID, or its start failed). The built-in `RTD` answers it as Excel does, `#N/A`.
pub const RTD_CONNECT_FAILED: &str = "dc-snz.23: RTD connect failed: ";
/// What the owner's connector answers for one topic: the connection's lease and, while the
/// owner has not yet admitted it, the value ConnectData returned (its sequence is 1 for a new
/// connection). The provisional value is shown at once, as Excel shows it, but it is not
/// certified: the owner admits it as that sequence before the result is published.
#[derive(Clone, Debug, PartialEq)]
pub struct RtdConnection {
    /// Lease of the joined or newly started connection.
    pub lease: RtdLease,
    /// Sequence and value returned by ConnectData and awaiting admission, when present.
    pub provisional: Option<(u64, CalcValue)>,
}
/// The owner's capability to join or start a topic's connection, supplied for one evaluation as
/// a reference reader is. Calling it again for a topic already connected joins it (no second
/// ConnectData) and registers `caller` as one more cell that reads the topic. Absent in the
/// browser, where an RTD read is a typed refusal.
///
/// `declared` says who keeps the connection alive. A formula that reads the topic itself (the
/// built-in `RTD`) declares it for as long as the formula stays; an add-in's `xlfRtd` call does
/// not, since the native call's own record of what it asked for each time decides.
pub trait RtdConnector: fmt::Debug {
    /// Join or start a connection and record the caller's interest in its topic.
    fn connect(
        &self,
        topic: &TopicKey,
        caller: CellKey,
        declared: bool,
    ) -> Result<RtdConnection, String>;
    /// Whether the connection at `lease` returned `value` at `sequence` as its provisional value
    /// and the owner has not yet admitted it as that sequence. The owner admits it at the end of
    /// the step that made the connection, so a result that read it is certifiable now.
    fn provisional_pending(&self, _topic: &TopicKey, _lease: RtdLease, _sequence: u64) -> bool {
        false
    }
    /// The workbook's cells moved since the connector was last asked: `to` gives where each is now, None for one that
    /// is gone. For a connector that keeps its callers.
    fn cells_moved(&self, _to: &dyn Fn(CellKey) -> Option<CellKey>) {}
}
/// What the one read-or-connect rule gives a reader: the lease it read at and the value with the
/// sequence it was admitted (or provisionally observed) at, if there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct RtdTopicRead {
    /// Connection incarnation used for the read.
    pub lease: RtdLease,
    /// Sequence and value observed by the caller, if available.
    pub value: Option<(u64, CalcValue)>,
}
/// One immutable external input cut, fixed at command admission, keyed by topic identity. RTD
/// never completes a call. The cut is readable from any thread.
pub trait RtdCut: fmt::Debug + Send + Sync {
    /// Return the version of this command's immutable cut.
    fn version(&self) -> u64;
    /// Find an admitted value by topic key.
    fn get(&self, topic: &TopicKey) -> Option<RtdEntry>;
}

/// Host-owned identity and immutable read-view lease; no borrowed evaluator pointers.
#[derive(Clone)]
pub struct UserInvocationFrame {
    /// Identity allocated for this invocation.
    pub id: u64,
    /// Parent invocation identity for a nested call, if present.
    pub parent: Option<u64>,
    /// Host-owned snapshot used for reads during this activation.
    pub read_view: Rc<dyn Any>,
    /// Formula assignment evaluates on its owner, including thread-safe native UDFs.
    pub formula_entry: bool,
    /// A single-threaded calculation (Excel's `Range.Calculate`): thread-safe native UDFs are
    /// entered on the owner too. Excel 16.0.20527 entered every `QU$` call on its main thread
    /// there, the status 64 attempt and its retry alike (x17).
    pub single_threaded: bool,
    /// The calculation that calculates every formula again (Excel's `CalculateFull`) and makes this call.
    pub full_calculation: Option<u64>,
}
impl UserInvocationFrame {
    /// Allocate an invocation identity with its parent and read snapshot.
    pub fn new(parent: Option<u64>, read_view: Rc<dyn Any>) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT
            .fetch_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |n| n.checked_add(1),
            )
            .expect("invocation identity exhausted");
        Self {
            id,
            parent,
            read_view,
            formula_entry: false,
            single_threaded: false,
            full_calculation: None,
        }
    }
    /// Set whether the activation runs during formula assignment.
    pub fn with_formula_entry(mut self, entry: bool) -> Self {
        self.formula_entry = entry;
        self
    }
    /// Set whether the activation belongs to a single-threaded calculation.
    pub fn with_single_threaded(mut self, single: bool) -> Self {
        self.single_threaded = single;
        self
    }
    /// Set the calculation of every formula that the activation belongs to.
    pub fn with_full_calculation(mut self, calculation: Option<u64>) -> Self {
        self.full_calculation = calculation;
        self
    }
    /// Whether native calls of this invocation stay on the owner thread.
    pub fn owner_only(&self) -> bool {
        self.formula_entry || self.single_threaded
    }
}
impl fmt::Debug for UserInvocationFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserInvocationFrame")
            .field("id", &self.id)
            .field("parent", &self.parent)
            .field("formula_entry", &self.formula_entry)
            .field("single_threaded", &self.single_threaded)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
/// Progress reported after advancing an owned user-function activation.
pub enum UserFunctionStep {
    /// The activation yielded and can be resumed.
    Suspended,
    /// Park this activation until the owner delivers this request through its checked token.
    Awaiting {
        /// Request identity used by the owner to match completion.
        request: u64,
    },
    /// The activation returned its worksheet value.
    Complete(CalcValue),
}
/// A request identity for [`UserFunctionStep::Awaiting`] that no other call of this program has, whichever
/// adapter it belongs to: an owner finds the waiting call by it alone.
pub fn new_async_request() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
/// Owning activation. Resume never re-enters the procedure or repeats a completed effect.
pub trait UserFunctionInvocation: fmt::Debug {
    /// Advance the activation with the supplied evaluation context and work quantum.
    fn resume(
        &mut self,
        context: &mut dyn UserFunctionContext,
        quantum: u64,
    ) -> Result<UserFunctionStep, String>;
}

/// An owned reference identity. Tracked handles never identify a workbook by name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StoredReference {
    /// Reference stored directly as a value.
    Inline(ReferenceLike),
    /// Reference whose location is maintained by its owning workbook.
    Tracked {
        /// Identity of the workbook instance that owns the slot.
        owner: u64,
        /// Identity of the retained entry in that workbook.
        slot: u64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Reason a retained reference could not be created or resolved.
pub enum ReferenceHandleError {
    /// The reference belongs to another workbook instance.
    ForeignWorkbook,
    /// The workbook that owns the reference has closed.
    ClosedWorkbook,
    /// The referenced location was deleted.
    Deleted,
    /// The reference's read snapshot has expired.
    ExpiredView,
    /// An edit affecting the reference has no supported remapping.
    NotModelledEdit,
}
impl fmt::Display for ReferenceHandleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
/// Host service for retaining references across evaluator activations.
pub trait ReferenceHandles {
    /// Acquire an owned handle for the reference.
    fn retain(&self, reference: &ReferenceLike) -> Result<StoredReference, ReferenceHandleError>;
    /// Resolve a retained handle against the service's current view.
    fn resolve(&self, reference: &StoredReference) -> Result<ReferenceLike, ReferenceHandleError>;
    /// Release one retain. Inline/adapters without owned tracker slots need no action.
    fn release(&self, _reference: &StoredReference) {}
}

/// A registration's permission to end one semantic evaluation and request a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UserReevaluationReason {
    /// Allow reevaluation after an XLL returns from an uncalculated reference read.
    XllUncalcedUnwind,
    /// Allow reevaluation when provisionally observed arguments become final.
    ProvisionalArguments,
}

/// What a typed reference read gives an adapter: the value, or `Pending` when the reference is
/// valid but a producer it covers has not been calculated yet in this command. Only a
/// registration whose policy is [`UserReevaluationReason::XllUncalcedUnwind`] is told `Pending`
/// (Excel's status 64, `xlretUncalced`); every other reader gets the value or a fault as before.
/// A `Pending` read records no refusal: the adapter returns, the evaluation ends, and the engine
/// evaluates the formula again after the producer.
#[derive(Clone, Debug, PartialEq)]
pub enum ReferenceRead {
    /// The value returned by the read.
    Value(CalcValue),
    /// The producer still needs to calculate the requested value.
    Pending,
}

/// What a user function did, in one call, that its arguments don't account for. Such a call can't stand for what the
/// function would give if cells held other values.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BeyondArguments {
    /// It made its formula volatile.
    Volatile,
    /// It read RTD.
    LiveData,
    /// It read these cells, which are not among its arguments.
    Cells(crate::value::GridArea),
    /// It asked for the active sheet, the selection or something else of the workbook, or tried to change it.
    Workbook,
    /// It gives its value later.
    Later,
    /// It wasn't called, because user functions aren't at this moment.
    NotCalled,
    /// It asked not to be used at this moment, for this reason ([`UserFunctionContext::hold_back`]).
    HeldBack(std::sync::Arc<str>),
}

/// What user functions are called for (docs/design/fast-calc/SPEC.md, 5.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CallPurpose {
    /// The workbook is calculated.
    #[default]
    Calculation,
    /// Goal Seek or another search tries values.
    Search,
    /// A person looks at what other values would give, and nobody entered them.
    Exploring,
    /// A person enters a formula and sees what it comes to.
    Entry,
}

impl CallPurpose {
    /// Whether a person only looks, and has not asked for a result to keep.
    pub fn is_exploratory(self) -> bool {
        matches!(self, Self::Exploring | Self::Entry)
    }

    /// The word that a function gets.
    pub fn word(self) -> &'static str {
        match self {
            Self::Calculation => "calculation",
            Self::Search => "search",
            Self::Exploring => "exploring",
            Self::Entry => "entry",
        }
    }
}

const PURPOSE: &str = "DNACALC.PURPOSE";
const HOLDBACK: &str = "DNACALC.HOLDBACK";

/// Whether [`exploring_function`] answers to this name.
pub fn is_exploring_function(name: &str) -> bool {
    [PURPOSE, HOLDBACK].iter().any(|own| own.eq_ignore_ascii_case(name))
}

/// The two functions of DNA Calc by which a user function asks what it is called for and ends a call without a result
/// (docs/design/fast-calc/SPEC.md, 5.5), when `name` is one of them. Add-ins call them through `xlUDF` and macros through
/// `Application.Run`. Excel doesn't know the names, so there the function goes on as usual. A call without a context is
/// one of the ordinary calculation.
pub fn exploring_function(name: &str, arguments: &[CalcValue], context: Option<&mut dyn UserFunctionContext>) -> Option<CalcValue> {
    if name.eq_ignore_ascii_case(PURPOSE) {
        Some(CalcValue::text(crate::value::ExcelText::from_interop_assignment(context.map(|context| context.purpose()).unwrap_or_default().word())))
    } else if name.eq_ignore_ascii_case(HOLDBACK) {
        let reason = match arguments.first().map(CalcValue::core_ref) {
            Some(crate::value::CoreRef::Text(text)) => text.to_string_lossy(),
            _ => String::new(),
        };
        Some(CalcValue::logical(context.is_some_and(|context| context.hold_back(&reason))))
    } else {
        None
    }
}

/// A user function. The default host entry reads references eagerly; adapters can instead
/// use live reference/caller services for one invocation. An adapter
/// returns worksheet errors as values and execution failures as diagnostics (mapped to #VALUE!).
/// No Send/Sync promise is made: a desktop add-in may belong to its owning thread.
pub trait UserFunction: fmt::Debug {
    /// Owner-granted permission to run an argument-ready call before cached-read
    /// observers in the measured Full/Rebuild profile. This is independent of
    /// thread safety, memoization and permission to replay an invocation.
    fn permits_early_execution(&self) -> bool {
        false
    }
    /// The number that the function's bare name gives in a formula: the register ID of a C API add-in's function.
    fn register_id(&self) -> Option<u64> {
        None
    }
    /// Maximum independent scalar-cell activations allowed together. This is
    /// fixed when registering the callable; adapters opt in explicitly.
    fn max_parallel_calls(&self) -> usize {
        1
    }
    /// Whether other cells may calculate while a call of this function waits for its result
    /// ([`UserFunctionStep::Awaiting`]). Such a call is also entered again when a cell it read
    /// changes later in the same calculation, so it must have no effect but its value.
    fn allows_concurrent_async(&self) -> bool {
        false
    }
    /// The function promises to work on its arguments alone, so a data table can call it for values that no cell has,
    /// and the workbook needn't answer questions for it. Fast-calc doesn't ask: it watches each call
    /// ([`BeyondArguments`]).
    fn uses_only_arguments(&self) -> bool {
        false
    }
    /// What each call of the function does beside working on its arguments, as far as its registration tells.
    fn always_beyond_arguments(&self) -> Option<BeyondArguments> {
        None
    }
    /// Return the registration's explicit permission to reevaluate a completed attempt.
    fn reevaluation_policy(&self) -> Option<UserReevaluationReason> {
        None
    }
    /// Adapters sharing project state return the same lane while their leases are alive.
    fn state_lane(&self) -> Option<u64> {
        None
    }
    /// Whether the adapter allows nested entry while an activation is running.
    fn permits_reentry(&self) -> bool {
        false
    }
    /// Whether the adapter reads cached workbook values.
    fn cached_reads(&self) -> bool {
        false
    }
    /// Per declared parameter, whether a reference written alone as that argument reaches the
    /// function as a reference object the worksheet does not read first (a VBA `Variant` or
    /// object parameter: the procedure receives a `Range`). Excel does not recalculate such a
    /// call when the referenced cell is recalculated because it is volatile or reads a volatile
    /// cell (VOLATILITY.md section 1, probes X7 and instr; the 23-cell recalculation probe,
    /// cells B5, B15 and B17). Empty, the default, claims no such parameter.
    fn unread_reference_parameters(&self) -> &[bool] {
        &[]
    }
    /// Invoke the synchronous entry with the supplied worksheet arguments.
    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String>;

    /// Prepare a cooperative activation when this exact signature/body supports it. None is
    /// a declared synchronous interval, chosen before entry; errors never fall back or replay.
    fn begin_call(
        &self,
        _arguments: &[CalcValue],
        _frame: UserInvocationFrame,
        _context: &mut dyn UserFunctionContext,
    ) -> Result<Option<Box<dyn UserFunctionInvocation>>, String> {
        Ok(None)
    }

    /// Reference-aware host entry. Eager adapters keep the original value-call behavior.
    fn call_with_context(
        &self,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        let arguments = arguments
            .iter()
            .map(|value| match value.as_reference() {
                Some(reference) => context.argument_values_of(reference),
                None => Ok(value.clone()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.call(&arguments)
    }
}

/// The sheet and the selection a person has active in the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserView {
    /// Sheet selected in the caller's captured workbook view.
    pub active_sheet: crate::value::SheetId,
    /// The active cell of the selection.
    pub selection: CellKey,
    /// The selected areas, in selection order, as `Application.Selection` reads them (the recorded hidden
    /// Excel answers `$B$2:$C$3` for a multi-cell selection). Empty: the selection is the active cell alone.
    pub areas: std::sync::Arc<[crate::value::GridArea]>,
    /// The application and workbook settings VBA reads (`Application.Calculation` and the
    /// others), as the host holds them for this evaluation. `None` when the host does not model
    /// them: the reads are then typed refusals.
    pub settings: Option<AppSettings>,
}

/// The settings a worksheet function can read through the object model, as one snapshot
/// (dc-oxh8w.52). The host fills it from the same state its own session reads answer from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppSettings {
    /// `Application.Calculation`: -4105 automatic, -4135 manual or 2 semiautomatic.
    pub calculation: i32,
    /// `Application.CalculateBeforeSave`.
    pub calculate_before_save: bool,
    /// `Application.Iteration`.
    pub iteration: bool,
    /// `Application.MaxIterations`.
    pub max_iterations: u32,
    /// `Application.MaxChange`, as binary64 bits.
    pub max_change_bits: u64,
    /// `Workbook.Date1904`.
    pub date1904: bool,
    /// `Workbook.PrecisionAsDisplayed`.
    pub precision_as_displayed: bool,
}

/// Services borrowed only for one synchronous call. The evaluator owns the reader and caller;
/// adapters can retain reference identities, and must read their values through this context.
pub trait UserFunctionContext {
    /// Return the formula cell responsible for the call, if available.
    fn caller(&self) -> Option<CellKey>;
    /// The cells of the formula responsible for the call: more than one for an array formula entered over a range.
    fn caller_area(&self) -> Option<crate::value::GridArea> {
        self.caller().map(crate::value::GridArea::cell)
    }
    /// What the function is called for.
    fn purpose(&self) -> CallPurpose {
        CallPurpose::default()
    }
    /// The function gives no result now, for this reason: what it returns is thrown away. False where that can't be, as
    /// in an ordinary calculation.
    fn hold_back(&mut self, _reason: &str) -> bool {
        false
    }
    /// The calculation's settings: the workbook's date system, the host's locale profile and the
    /// clock. `None` when the host gives none; a call that needs one of them refuses.
    fn environment(&self) -> Option<crate::locale::CalcEnvironment> {
        None
    }
    /// What the person looking at the application has active: the host's answer for VBA's
    /// `ActiveSheet` and `Selection`. In Excel a worksheet function sees the user's sheet and
    /// selection, not its caller's (measured, dc-0f1k.12). `None` when the host does not model
    /// that view: the calls are then typed refusals.
    fn user_view(&mut self) -> Option<UserView> {
        None
    }
    /// The function uses the object model for more than the values and the places of cells.
    fn asks_workbook(&mut self) {}
    /// The answer of one of Excel's macro functions about a workbook ([`crate::WorkbookFacts::information`]), by its
    /// C API number. `Err` has the status that the add-in gets.
    fn information(&mut self, function: i32, operands: &[CalcValue], home: Option<crate::value::SheetId>) -> Result<CalcValue, (i32, String)> {
        let _ = (operands, home);
        Err((32, format!("dc-9x1fr: macro function {function} needs a workbook")))
    }
    /// The plain name of a sheet (for `ActiveSheet.Name`), from the same metadata view as
    /// [`UserFunctionContext::reference_qualifier`].
    fn sheet_name(&mut self, _sheet: crate::value::SheetId) -> Result<String, String> {
        Err(self.refuse("sheet names without an admitted metadata view"))
    }
    /// The current workbook/sheet qualifier of a local reference, without `!`.
    /// Reads metadata only; no formula value is demanded or observed.
    fn reference_qualifier(&mut self, _sheet: crate::value::SheetId) -> Result<String, String> {
        Err(self.refuse("reference names without an admitted metadata view"))
    }
    /// Exact provider generation admitted for this invocation, after table replacement.
    fn callable_identity(&self) -> Option<UserCallableIdentity> {
        None
    }
    /// The cut's value for `topic` at `lease`, recording the read. `None` when the cut holds
    /// nothing for that lease.
    fn rtd_value(
        &mut self,
        _topic: &TopicKey,
        _lease: RtdLease,
    ) -> Result<Option<RtdEntry>, String> {
        Err(self.refuse_by("RTD input without an admitted input view", "dc-hsa5.4"))
    }
    /// The one rule for reading a topic from a function: join or start its connection through
    /// the owner's connector, and take the cut's admitted value, or the connection's
    /// provisional one while it awaits admission. The read is recorded with the sequence used.
    fn read_topic(&mut self, _topic: &TopicKey, _declared: bool) -> Result<RtdTopicRead, String> {
        Err(self.refuse_by("RTD read without an owner connector", "dc-snz.23"))
    }
    /// End this semantic evaluation after an unresolved read. The registration authorizes the reason.
    fn request_reevaluation(&mut self, _reason: UserReevaluationReason) -> Result<(), String> {
        Err(self.refuse_by("semantic reevaluation without an owner", "dc-hsa5.4"))
    }
    /// Invocation-aware callback; never queue it behind the caller's waiting activation.
    fn call_user_function(
        &mut self,
        _name: &str,
        _arguments: &[CalcValue],
    ) -> Result<CalcValue, String> {
        Err(self.refuse_by(
            "nested user callbacks without an invocation frame",
            "dc-hsa5.4",
        ))
    }
    /// Consume the return supplied to this activation. It is unavailable in another frame.
    fn take_async_result(&mut self, _request: u64) -> Option<CalcValue> {
        None
    }
    /// Retain a reference using the host's reference service.
    fn retain_reference(
        &mut self,
        reference: &ReferenceLike,
    ) -> Result<StoredReference, ReferenceHandleError> {
        Ok(StoredReference::Inline(reference.clone()))
    }
    /// Resolve a retained reference through the host's read view.
    fn resolve_reference(
        &mut self,
        reference: &StoredReference,
    ) -> Result<ReferenceLike, ReferenceHandleError> {
        match reference {
            StoredReference::Inline(reference) => Ok(reference.clone()),
            _ => Err(ReferenceHandleError::ForeignWorkbook),
        }
    }
    /// Return the frame for the current activation, if supplied by the host.
    fn invocation(&self) -> Option<&UserInvocationFrame> {
        None
    }
    /// Set this formula cell's volatility for the current evaluation. The last executed
    /// request wins; a host that only performs explicit calls may ignore scheduling effects.
    fn set_volatile(&mut self, _volatile: bool) {}
    /// Record a host capability refusal. It must survive VBA error handlers and formula IFERROR.
    fn refuse(&mut self, reason: &'static str) -> String;
    /// Record the adapter that owns an absent capability. Older adapters keep their default
    /// owner through `refuse`; native adapters can identify their own work package.
    fn refuse_by(&mut self, reason: &'static str, _owner: &'static str) -> String {
        self.refuse(reason)
    }
    /// Read worksheet values addressed by the reference.
    fn values_of(&mut self, reference: &ReferenceLike) -> Result<CalcValue, String>;
    /// Explicit scalar-argument readiness is a dependency, distinct from a VBA Range read.
    fn argument_values_of(&mut self, reference: &ReferenceLike) -> Result<CalcValue, String> {
        self.values_of(reference)
    }
    /// A read from inside the call (an XLL's xlCoerce) that tells a pending producer apart from
    /// a value or a fault. The default never reports `Pending`.
    fn read_reference(&mut self, reference: &ReferenceLike) -> Result<ReferenceRead, String> {
        self.values_of(reference).map(ReferenceRead::Value)
    }
    /// The same for preparing a value argument before entry: `Pending` means the call must not
    /// be entered in this evaluation. The default never reports `Pending`.
    fn read_argument(&mut self, reference: &ReferenceLike) -> Result<ReferenceRead, String> {
        self.argument_values_of(reference).map(ReferenceRead::Value)
    }
    /// Invoke the ordinary CalcFunc catalogue through the evaluator's existing call route.
    fn worksheet_function(
        &mut self,
        name: &str,
        arguments: &[CalcValue],
    ) -> Result<CalcValue, String>;
    /// The same worksheet callback, retaining the native adapter that owns an absent service.
    fn worksheet_function_for(
        &mut self,
        name: &str,
        arguments: &[CalcValue],
        _owner: &'static str,
    ) -> Result<CalcValue, String> {
        self.worksheet_function(name, arguments)
    }
    /// Compile and run a constant worksheet expression through the owning formula route.
    /// References, defined names, nested user calls and volatility require a broader contract.
    fn evaluate_constant_expression(
        &mut self,
        _expression: &str,
        owner: &'static str,
    ) -> Result<CalcValue, String> {
        Err(self.refuse_by("constant expression evaluation without an owner", owner))
    }
}

#[cfg(test)]
mod rtd_call_tests {
    use super::*;
    use crate::value::{ExcelText, WorksheetErrorCode};

    /// A context whose topic read records the topics it was asked for (the arguments' text is
    /// the shared rule's, not the context's CONCAT).
    #[derive(Default)]
    struct Recording {
        topics: Vec<(TopicKey, bool)>,
        fail_connect: bool,
        empty_value: bool,
    }
    impl UserFunctionContext for Recording {
        fn caller(&self) -> Option<CellKey> {
            None
        }
        fn refuse(&mut self, reason: &'static str) -> String {
            reason.to_owned()
        }
        fn values_of(&mut self, _: &ReferenceLike) -> Result<CalcValue, String> {
            Err("no references in this test".into())
        }
        fn worksheet_function(
            &mut self,
            name: &str,
            arguments: &[CalcValue],
        ) -> Result<CalcValue, String> {
            assert_eq!(name, "CONCAT");
            let value = &arguments[0];
            let text = if let Some(text) = value.as_text() {
                text.to_string_lossy()
            } else if let Some(number) = value.as_number() {
                format!("{number}")
            } else if let Some(flag) = value.as_logical() {
                if flag { "TRUE" } else { "FALSE" }.to_owned()
            } else {
                return Err("unexpected argument".into());
            };
            Ok(CalcValue::text(ExcelText::from_interop_assignment(&text)))
        }
        fn read_topic(&mut self, topic: &TopicKey, declared: bool) -> Result<RtdTopicRead, String> {
            self.topics.push((topic.clone(), declared));
            if self.fail_connect {
                return Err(format!("{RTD_CONNECT_FAILED}no server"));
            }
            Ok(RtdTopicRead {
                lease: RtdLease(7),
                value: Some((
                    1,
                    if self.empty_value {
                        CalcValue::empty()
                    } else {
                        CalcValue::number(5.0)
                    },
                )),
            })
        }
    }
    fn text(value: &str) -> CalcValue {
        CalcValue::text(ExcelText::from_interop_assignment(value))
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn numeric_and_text_topics_are_one_topic() {
        // Measured in Excel 16.0 (dc-snz.23.4): the number 1 and the text "1" are one topic, as
        // are TRUE and "TRUE". The add-in's xlfRtd and the typed RTD() both reach this rule.
        let ask = |topic: CalcValue| {
            let mut context = Recording::default();
            let read = read_rtd_call(
                &mut context,
                &[text("Prog.Id"), CalcValue::missing(), topic],
                false,
            )
            .unwrap();
            assert_eq!(read.value, CalcValue::number(5.0));
            assert_eq!(read.lease, Some(RtdLease(7)));
            context.topics.remove(0)
        };
        assert_eq!(ask(CalcValue::number(1.0)), ask(text("1")));
        assert_eq!(ask(CalcValue::logical(true)), ask(text("TRUE")));
        assert_ne!(ask(CalcValue::number(1.0)), ask(text("2")));
        // The ProgID folds case, an omitted server is an empty one, topics compare exactly.
        let (topic, declared) = ask(CalcValue::number(1.0));
        assert_eq!(topic, TopicKey::new("prog.id", "", &["1".to_owned()]));
        assert!(!declared);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn empty_value_shows_zero_and_connect_failure_na() {
        let arguments = [text("P"), CalcValue::empty(), text("t")];
        let mut context = Recording {
            empty_value: true,
            ..Recording::default()
        };
        let read = read_rtd_call(&mut context, &arguments, true).unwrap();
        assert_eq!(read.value, CalcValue::number(0.0));
        assert!(context.topics[0].1, "the typed route declares its dependency");
        let mut context = Recording {
            fail_connect: true,
            ..Recording::default()
        };
        let read = read_rtd_call(&mut context, &arguments, true).unwrap();
        assert_eq!(read.value, CalcValue::error(WorksheetErrorCode::NA));
        assert_eq!(read.lease, None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn error_remote_and_short_calls() {
        let mut context = Recording::default();
        let read = read_rtd_call(
            &mut context,
            &[text("P"), CalcValue::missing(), CalcValue::error(WorksheetErrorCode::Div0)],
            false,
        )
        .unwrap();
        assert_eq!(read.value, CalcValue::error(WorksheetErrorCode::Div0));
        assert!(context.topics.is_empty(), "an error argument connects nothing");
        assert!(read_rtd_call(&mut context, &[text("P"), text("remotehost"), text("t")], false).is_err());
        assert!(read_rtd_call(&mut context, &[text("P"), text("")], false).is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn one_argument_rule_for_every_route() {
        use crate::value::CalcArray;
        let array = CalcValue::array(CalcArray::from_scalar(text("a")));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        // The first error in argument order, unless an array comes before it.
        assert_eq!(
            rtd_arguments(&[text("P"), div0.clone(), array.clone()]),
            RtdArguments::Shown(div0.clone())
        );
        assert!(matches!(
            rtd_arguments(&[text("P"), array, div0.clone()]),
            RtdArguments::NotModelled(1, _)
        ));
        // A LAMBDA, whose core is #CALC!, is read as #VALUE! at its place in argument order.
        #[derive(Debug)]
        struct Handle;
        impl crate::value::OpaqueCallable for Handle {
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
        }
        let lambda = CalcValue::callable(crate::value::CallableValue::new(
            crate::value::CallableArityShape::exact(1),
            "LAMBDA(x,x)",
            std::sync::Arc::new(Handle),
        ));
        assert_eq!(
            rtd_arguments(&[lambda.clone(), text(""), text("t")]),
            RtdArguments::Shown(CalcValue::error(WorksheetErrorCode::Value))
        );
        assert_eq!(
            rtd_arguments(&[text("P"), div0.clone(), lambda.clone()]),
            RtdArguments::Shown(div0.clone())
        );
        assert_eq!(
            rtd_arguments(&[text("P"), lambda, div0]),
            RtdArguments::Shown(CalcValue::error(WorksheetErrorCode::Value))
        );
        // The server is part of the topic; the connector route refuses a named one, the route
        // without a connector answers #N/A for any.
        assert_eq!(
            rtd_arguments(&[text("Prog.Id"), text("host"), CalcValue::number(1.0), CalcValue::empty()]),
            RtdArguments::Topic(TopicKey::new("prog.id", "host", &["1".to_owned(), String::new()]))
        );
    }
}

#[cfg(test)]
mod user_view_tests {
    use super::*;

    /// A clone of the view the evaluator takes for each formula shares the selected areas: no
    /// per-evaluation heap allocation (dc-qdco5).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cloning_a_user_view_shares_its_areas() {
        let sheet = crate::value::IdAllocator::<crate::value::SheetId>::new().issue().unwrap();
        let at = CellKey::new(sheet, 2, 2).unwrap();
        let view = UserView {
            active_sheet: sheet,
            selection: at,
            areas: std::sync::Arc::from(vec![crate::value::GridArea::cell(at)]),
            settings: None,
        };
        let copy = view.clone();
        assert!(std::sync::Arc::ptr_eq(&view.areas, &copy.areas));
        assert_eq!(copy.areas.len(), 1);
    }
}

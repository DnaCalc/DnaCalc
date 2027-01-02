//! The one RTD client (dc-snz.23, dc-5rwgm). Moved from calc-com-host's `rtd.rs` and `rtd_native.rs`
//! so that every transport shares it: [`RtdClient`] keeps Excel's logical topics (one topic, one
//! connection, however many cells ask), the leases and sequences the owner admits, the native
//! calls' declarations and the replacement handoff; [`RtdServers`] keeps the server objects behind
//! them, exactly as Excel drives an `IRtdServer`: ServerStart on the first topic, ConnectData,
//! RefreshData under the throttle after UpdateNotify, Heartbeat, DisconnectData, and
//! ServerTerminate when the last topic of a server goes (measured, dc-26wtr.1.2).
//!
//! A server object is an [`RtdServerObject`]; an [`RtdServerSource`] makes one for a ProgID.
//! On Windows calc-com-host supplies COM servers (`CoCreateInstance` from the registry). Off
//! Windows [`XllServers`] asks the loaded add-ins: an add-in that serves RTD exports
//! `DnaCalcRtdCreate` and the six server entries below, and calls the [`RtdNotices`] it is handed
//! at ServerStart from any thread, as an RTD server calls Excel's `IRTDUpdateEvent`.
//!
//! The add-in's C ABI (`DnaCalc*` exports; strings are NUL-terminated UTF-16, statuses HRESULTs):
//!
//! ```c
//! typedef struct DnaCalcRtdValue { int32_t vt; int32_t reserved; double number; const char16_t* text; int32_t length; int32_t reserved2; } DnaCalcRtdValue;
//! typedef int32_t (*DnaCalcRtdSink)(void* context, int32_t status, int32_t topic, const DnaCalcRtdValue* value);
//! typedef struct DnaCalcRtdEvents { void* context; void (*update_notify)(void*); int32_t (*heartbeat_interval)(void*);
//!                                   int32_t (*set_heartbeat_interval)(void*, int32_t); void (*disconnect)(void*); } DnaCalcRtdEvents;
//! int64_t DnaCalcRtdCreate(const char16_t* progId);                     /* a server handle, or 0: not served here */
//! int32_t DnaCalcRtdServerStart(int64_t server, const DnaCalcRtdEvents* events, int32_t* started);
//! int32_t DnaCalcRtdConnectData(int64_t server, int32_t topic, const char16_t* const* strings, int32_t count,
//!                               DnaCalcRtdSink sink, void* context);   /* the sink gets the topic's value once */
//! int32_t DnaCalcRtdRefreshData(int64_t server, DnaCalcRtdSink sink, void* context, int32_t* count);
//! int32_t DnaCalcRtdDisconnectData(int64_t server, int32_t topic);
//! int32_t DnaCalcRtdHeartbeat(int64_t server, int32_t* alive);
//! int32_t DnaCalcRtdServerTerminate(int64_t server);                   /* the handle is released */
//! void DnaCalcBindRtd(int32_t version);                                /* optional: the host serves RTD (version 1) */
//! ```
//!
//! `vt` is the VARIANT type the value would have crossing COM, and the value rule is the COM
//! transport's: empty, null, the integer and floating kinds, dates as their serial number, text, logicals and the eight worksheet
//! errors are values; an array is `#N/A`; any other kind is a type mismatch. A sink's `status` is
//! non-zero for a RefreshData column whose topic ID is not a 32-bit integer.
use crate::{RtdConnection, RtdConnector, RtdLease, RtdProvider, RtdService, TopicKey};
use calc_value::{CalcValue, CellKey};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering},
    },
    time::Instant,
};

/// The HRESULTs the server set answers with, as COM's.
pub mod status {
    pub const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
    pub const E_UNEXPECTED: i32 = 0x8000_FFFF_u32 as i32;
    pub const E_FAIL: i32 = 0x8000_4005_u32 as i32;
    pub const E_POINTER: i32 = 0x8000_4003_u32 as i32;
    pub const RPC_E_WRONG_THREAD: i32 = 0x8001_010E_u32 as i32;
    pub const CO_E_OBJNOTCONNECTED: i32 = 0x8004_01FD_u32 as i32;
    pub const DISP_E_TYPEMISMATCH: i32 = 0x8002_0005_u32 as i32;
    pub const DISP_E_PARAMNOTFOUND: i32 = 0x8002_0004_u32 as i32;
    pub const REGDB_E_CLASSNOTREG: i32 = 0x8004_0154_u32 as i32;
}
use status::*;

fn checked(code: i32, operation: &str) -> Result<(), String> {
    if code < 0 {
        Err(format!("dc-snz.23: RTD {operation}: {code:#x}"))
    } else {
        Ok(())
    }
}
/// Milliseconds on one monotonic clock for the whole process.
fn now() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// What a server's update callback (Excel's `IRTDUpdateEvent`) records. Any thread may call it;
/// it holds only atomics. The owner reads it on its own turn.
#[derive(Debug)]
pub struct RtdNotices {
    alive: AtomicBool,
    dirty: AtomicBool,
    heartbeat: AtomicI32,
    notified: AtomicU64,
}
impl RtdNotices {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            alive: AtomicBool::new(true),
            dirty: AtomicBool::new(false),
            heartbeat: AtomicI32::new(15000),
            notified: AtomicU64::new(now()),
        })
    }
    /// `UpdateNotify`: the server has new values for RefreshData. Ignored once disconnected.
    pub fn update_notify(&self) {
        if self.alive.load(Ordering::Acquire) {
            self.notified.fetch_max(now(), Ordering::AcqRel);
            self.dirty.store(true, Ordering::Release);
            calc_xll_abi::log(|| "RTD UpdateNotify".into());
        }
    }
    pub fn heartbeat_interval(&self) -> i32 {
        self.heartbeat.load(Ordering::Acquire)
    }
    /// `HeartbeatInterval` put: a negative interval is refused, as COM's `E_INVALIDARG`.
    pub fn set_heartbeat_interval(&self, value: i32) -> Result<(), i32> {
        if value < 0 {
            return Err(E_INVALIDARG);
        }
        self.heartbeat.store(value, Ordering::Release);
        Ok(())
    }
    /// `Disconnect`: the server will notify no more.
    pub fn disconnect(&self) {
        self.alive.store(false, Ordering::Release);
    }
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }
    /// Whether an UpdateNotify arrived since the last take.
    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::Acquire)
    }
}

/// One RefreshData column: its topic ID (or the status that it is not a 32-bit integer) and its
/// value (or the status that the value kind is refused). Columns are read in order, as the COM
/// transport reads its SAFEARRAY, so an error stops the batch at that column.
pub type RefreshColumn = Result<(i32, Result<CalcValue, i32>), i32>;

/// One RTD server object, driven only on the owning thread. Errors are HRESULTs.
pub trait RtdServerObject {
    /// ServerStart with the server's update callback; returns the server's own answer (1 started).
    fn server_start(&mut self, notices: &Arc<RtdNotices>) -> Result<i32, i32>;
    /// ConnectData for a new topic (newValues true); the inner error is a refused value kind.
    fn connect_data(
        &mut self,
        topic: i32,
        strings: &[String],
    ) -> Result<Result<CalcValue, i32>, i32>;
    /// RefreshData: the changed topics and their values.
    fn refresh_data(&mut self) -> Result<Vec<RefreshColumn>, i32>;
    fn disconnect_data(&mut self, topic: i32) -> Result<(), i32>;
    fn heartbeat(&mut self) -> Result<i32, i32>;
    fn server_terminate(&mut self) -> Result<(), i32>;
    /// The handle of the add-in whose code this is, when the source knows it. That add-in stays while the server runs.
    fn module(&self) -> Option<usize> {
        None
    }
}
/// Makes the server object for a ProgID (`REGDB_E_CLASSNOTREG` when nothing serves it).
pub trait RtdServerSource {
    fn create(&mut self, progid: &str) -> Result<Box<dyn RtdServerObject>, i32>;
}

struct Server {
    object: Box<dyn RtdServerObject>,
    notices: Arc<RtdNotices>,
    topics: BTreeSet<i32>,
    retired: BTreeSet<i32>,
    refresh: Option<u64>,
    heartbeat: u64,
    /// It will answer no more, and that was reported.
    ended: bool,
    stop_attempted: bool,
    stop_error: Option<i32>,
}
impl Server {
    fn new(object: Box<dyn RtdServerObject>) -> Self {
        Self {
            object,
            notices: RtdNotices::new(),
            topics: BTreeSet::new(),
            retired: BTreeSet::new(),
            refresh: None,
            heartbeat: now(),
            ended: false,
            stop_attempted: false,
            stop_error: None,
        }
    }
    fn poll(
        &mut self,
        now: u64,
        throttle: u64,
        publish: &mut impl FnMut(i32, &CalcValue) -> Result<(), i32>,
    ) -> Result<(), i32> {
        if !self.notices.is_alive() {
            self.ended = true;
            return Err(CO_E_OBJNOTCONNECTED);
        }
        let heartbeat = self.notices.heartbeat_interval();
        let last = self
            .notices
            .notified
            .load(Ordering::Acquire)
            .max(self.heartbeat);
        if heartbeat > 0 && now.saturating_sub(last) >= heartbeat as u64 {
            self.heartbeat = now;
            if self.object.heartbeat()? <= 0 {
                self.ended = true;
                return Err(CO_E_OBJNOTCONNECTED);
            }
        }
        if self
            .refresh
            .is_some_and(|at| now.saturating_sub(at) < throttle)
            || !self.notices.take_dirty()
        {
            return Ok(());
        }
        let result = self.object.refresh_data();
        self.refresh = Some(now);
        calc_xll_abi::log(|| format!("RTD RefreshData -> {result:?}"));
        let columns = match result {
            Ok(columns) => columns,
            // Excel (rtd1 D, 2026-12-10): a RefreshData that fails turns every cell of that
            // server to #N/A, whichever topic failed; the topics stay connected (no
            // DisconnectData, no ServerTerminate) and the next UpdateNotify refreshes again,
            // giving values back only to the topics it returns. Other servers are untouched.
            Err(_) => {
                let na = CalcValue::error(calc_value::WorksheetErrorCode::NA);
                for &topic in &self.topics {
                    publish(topic, &na)?;
                }
                return Ok(());
            }
        };
        for column in columns {
            let (topic, value) = column?;
            if !self.topics.contains(&topic) {
                if self.retired.contains(&topic) {
                    continue;
                }
                return Err(E_INVALIDARG);
            }
            publish(topic, &value?)?;
        }
        Ok(())
    }
    fn stop(&mut self) -> Result<(), i32> {
        if self.stop_attempted {
            return self.stop_error.map_or(Ok(()), Err);
        }
        self.stop_attempted = true;
        self.ended = true;
        self.notices.disconnect();
        let mut first = None;
        for topic in &self.topics {
            if let Err(e) = self.object.disconnect_data(*topic) {
                first.get_or_insert(e);
            }
        }
        if let Err(e) = self.object.server_terminate() {
            first.get_or_insert(e);
        }
        if first.is_none() {
            self.topics.clear();
        }
        self.stop_error = first;
        first.map_or(Ok(()), Err)
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// The running RTD servers of one owner, by ProgID, and the transport topic IDs Excel gives them.
pub struct RtdServers {
    owner: std::thread::ThreadId,
    closed: bool,
    close_error: Option<i32>,
    throttle: u64,
    source: Box<dyn RtdServerSource>,
    servers: BTreeMap<String, Server>,
    topics: BTreeMap<i32, String>,
}
impl RtdServers {
    /// Excel's measured default throttle: 2,000 ms between RefreshData calls to one server.
    pub const DEFAULT_THROTTLE_MS: u64 = 2000;
    pub fn new(source: Box<dyn RtdServerSource>) -> Self {
        Self {
            owner: std::thread::current().id(),
            closed: false,
            close_error: None,
            throttle: Self::DEFAULT_THROTTLE_MS,
            source,
            servers: BTreeMap::new(),
            topics: BTreeMap::new(),
        }
    }
    fn check(&self) -> Result<(), i32> {
        if std::thread::current().id() != self.owner {
            return Err(RPC_E_WRONG_THREAD);
        }
        if self.closed {
            return Err(CO_E_OBJNOTCONNECTED);
        }
        Ok(())
    }
    fn server(&mut self, progid: &str) -> Result<&mut Server, i32> {
        if let Some(server) = self.servers.get(progid) {
            // It is here only because it did not stop: it is not started a second time.
            if server.stop_attempted {
                return Err(server.stop_error.unwrap_or(CO_E_OBJNOTCONNECTED));
            }
        } else {
            if progid.is_empty() || progid.contains(['\\', '/']) {
                return Err(E_INVALIDARG);
            }
            let mut server = Server::new(self.source.create(progid)?);
            let notices = server.notices.clone();
            let result = server.object.server_start(&notices);
            if !matches!(result, Ok(started) if started > 0) {
                let failure = result.err().unwrap_or(E_FAIL);
                if server.stop().is_err() {
                    // Kept, so that its add-in stays loaded. `close` reports the error.
                    self.servers.insert(progid.into(), server);
                }
                return Err(failure);
            }
            self.servers.insert(progid.into(), server);
        }
        Ok(self.servers.get_mut(progid).unwrap())
    }
    pub fn connect(
        &mut self,
        progid: &str,
        topic: i32,
        strings: &[String],
    ) -> Result<CalcValue, i32> {
        self.check()?;
        if topic <= 0
            || self.topics.contains_key(&topic)
            || strings.is_empty()
            || strings.len() > 253
        {
            return Err(E_INVALIDARG);
        }
        let server = self.server(progid)?;
        let error = match server.object.connect_data(topic, strings) {
            Ok(Ok(value)) => {
                server.topics.insert(topic);
                self.topics.insert(topic, progid.into());
                return Ok(value);
            }
            Ok(Err(error)) => {
                let _ = server.object.disconnect_data(topic);
                server.retired.insert(topic);
                error
            }
            Err(error) => error,
        };
        // No topic will ever end this server when its first one failed.
        if server.topics.is_empty() && server.stop().is_ok() {
            self.servers.remove(progid);
        }
        Err(error)
    }
    /// Read what changed at every server. A server that fails is reported after the others
    /// were read, and one that ended (`Disconnect`, or a missed heartbeat) only once: its
    /// topics keep their last values.
    pub fn poll(
        &mut self,
        mut publish: impl FnMut(i32, &CalcValue) -> Result<(), i32>,
    ) -> Result<(), i32> {
        self.check()?;
        let now = now();
        let mut first = None;
        for server in self.servers.values_mut() {
            if !server.ended
                && let Err(error) = server.poll(now, self.throttle, &mut publish)
            {
                first.get_or_insert(error);
            }
        }
        first.map_or(Ok(()), Err)
    }
    /// Disconnect a topic, and stop its server when it was the last one. The topic is gone also
    /// when the server fails at that; the error says so once, and the other servers go on.
    pub fn disconnect(&mut self, topic: i32) -> Result<(), i32> {
        self.check()?;
        let key = self.topics.remove(&topic).ok_or(E_INVALIDARG)?;
        let server = self.servers.get_mut(&key).unwrap();
        let mut first = server.object.disconnect_data(topic).err();
        server.topics.remove(&topic);
        server.retired.insert(topic);
        if server.topics.is_empty() {
            match server.stop() {
                Ok(()) => {
                    self.servers.remove(&key);
                }
                Err(error) => {
                    first.get_or_insert(error);
                }
            }
        }
        first.map_or(Ok(()), Err)
    }
    pub fn close(&mut self) -> Result<(), i32> {
        if std::thread::current().id() != self.owner {
            return Err(RPC_E_WRONG_THREAD);
        }
        if self.closed {
            return self.close_error.map_or(Ok(()), Err);
        }
        self.closed = true;
        let mut first = None;
        for server in self.servers.values_mut() {
            if let Err(error) = server.stop() {
                first.get_or_insert(error);
            }
        }
        self.servers.retain(|_, server| server.stop_error.is_some());
        if first.is_none() {
            self.topics.clear();
        }
        self.close_error = first;
        first.map_or(Ok(()), Err)
    }
    /// The notices of the running server for `progid` (tests and diagnostics).
    pub fn notices(&self, progid: &str) -> Option<Arc<RtdNotices>> {
        self.servers
            .get(progid)
            .map(|server| server.notices.clone())
    }
    /// Set the minimum interval between two RefreshData calls to one server (Excel's
    /// `Application.RTD.ThrottleInterval`; measured only at its default, 2,000 ms).
    pub fn set_throttle(&mut self, milliseconds: u64) {
        self.throttle = milliseconds;
    }
}
impl Drop for RtdServers {
    fn drop(&mut self) {
        if self.close().is_err() {
            // A server that failed to stop is never dropped into a second ServerTerminate.
            std::mem::forget(std::mem::take(&mut self.servers));
        }
    }
}

// Worksheet numeric equality folds signed zero. Native operands must retain it,
// including inside arrays, when identifying a previous native call.
fn same_argument(left: &CalcValue, right: &CalcValue) -> bool {
    use calc_value::CoreRef;
    if left.is_excel_overflow() != right.is_excel_overflow() {
        return false;
    }
    match (left.core_ref(), right.core_ref()) {
        (CoreRef::Number(a), CoreRef::Number(b)) => a.to_bits() == b.to_bits(),
        (CoreRef::Array(a), CoreRef::Array(b)) => {
            a.shape() == b.shape()
                && a.is_boxed() == b.is_boxed()
                && a.iter_row_major()
                    .zip(b.iter_row_major())
                    .all(|(a, b)| same_argument(a, b))
        }
        _ => left == right,
    }
}
fn has_reference(value: &CalcValue) -> bool {
    value.as_reference().is_some()
        || value
            .as_array()
            .is_some_and(|array| array.iter_row_major().any(has_reference))
}
#[derive(Clone, Debug)]
pub struct RtdInput {
    pub topic: TopicKey,
    pub lease: RtdLease,
    pub sequence: u64,
    pub value: CalcValue,
}
struct Topic {
    key: TopicKey,
    callers: BTreeSet<CellKey>,
    // Keep the last input's logical lease until the owner retires it. Only
    // callers that still declare RTD keep its native transport connected.
    active_callers: BTreeSet<CellKey>,
    connected: bool,
    transport: i32,
    sequence: u64,
    last_value: CalcValue,
}
struct Declaration {
    provider: RtdProvider,
    caller: CellKey,
    arguments: Vec<CalcValue>,
    subscriptions: BTreeSet<u64>,
    inputs: BTreeSet<u64>,
    /// It asked for live data and gave #N/A or #GETTING_DATA: its answer comes later.
    waits: bool,
}
struct PendingDisconnect {
    caller: CellKey,
    subscription: u64,
    topic: Topic,
}
struct State {
    /// The live topics by lease. `by_key` finds a topic by Excel's identity: one topic, one
    /// ConnectData, however many cells (or add-ins) ask for it.
    topics: BTreeMap<u64, Topic>,
    by_key: BTreeMap<TopicKey, u64>,
    pending_disconnects: Vec<PendingDisconnect>,
    declarations: BTreeMap<u64, Declaration>,
    /// The topics a cell read through the owner's connector (the built-in RTD). A cell keeps them
    /// connected until its formula is replaced: no native call declares them.
    connector_reads: BTreeMap<CellKey, BTreeSet<u64>>,
    replacement_calls: Vec<Declaration>,
    renewed_inputs: BTreeMap<u64, u64>,
    next: u64,
    next_transport: i32,
    transports: BTreeMap<i32, u64>,
    updates: Vec<RtdInput>,
    initial_values: BTreeMap<u64, (u64, CalcValue)>,
    closed: bool,
    failure: Option<String>,
    close_failure: Option<String>,
}
impl State {
    /// `caller` keeps only the topics its calls declared and its own formula reads.
    fn release_undeclared(&mut self, caller: CellKey) {
        let mut declared: BTreeSet<_> = self
            .declarations
            .values()
            .filter(|call| call.caller == caller)
            .flat_map(|call| call.subscriptions.iter().copied())
            .collect();
        declared.extend(self.connector_reads.get(&caller).into_iter().flatten().copied());
        for (id, topic) in &mut self.topics {
            if !declared.contains(id) {
                topic.active_callers.remove(&caller);
            }
        }
    }
}
/// Owning-thread RTD client. Notifications carry no evaluator or Rust pointers. Thread-bound by
/// RefCell and the server set's thread check.
pub struct RtdClient {
    servers: RefCell<RtdServers>,
    state: RefCell<State>,
}
impl RtdClient {
    pub fn new(source: Box<dyn RtdServerSource>) -> Self {
        Self {
            servers: RefCell::new(RtdServers::new(source)),
            state: RefCell::new(State {
                topics: BTreeMap::new(),
                by_key: BTreeMap::new(),
                pending_disconnects: Vec::new(),
                declarations: BTreeMap::new(),
                connector_reads: BTreeMap::new(),
                replacement_calls: Vec::new(),
                renewed_inputs: BTreeMap::new(),
                next: 1,
                next_transport: 1,
                transports: BTreeMap::new(),
                updates: Vec::new(),
                initial_values: BTreeMap::new(),
                closed: false,
                failure: None,
                close_failure: None,
            }),
        }
    }
    /// Excel's `Application.RTD.ThrottleInterval` for this client's servers (default 2,000 ms).
    pub fn set_throttle_interval(&self, milliseconds: u64) {
        self.servers.borrow_mut().set_throttle(milliseconds);
    }
    /// The update notices of the running server for `progid` (ASCII-lowercase, as a topic's).
    pub fn server_notices(&self, progid: &str) -> Option<Arc<RtdNotices>> {
        self.servers.borrow().notices(progid)
    }
    /// Owner polls between activations. Inputs still require CalcHost.update_rtd admission.
    pub fn poll(&self) -> Result<Vec<RtdInput>, String> {
        self.poll_inputs(true)
    }
    /// A calculation can poll signals without destroying a completed native cache
    /// before its consumer activation has read the newly admitted input.
    pub fn poll_during_evaluation(&self) -> Result<Vec<RtdInput>, String> {
        self.poll_inputs(false)
    }
    fn poll_inputs(&self, retire_unused: bool) -> Result<Vec<RtdInput>, String> {
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD poll")?;
        let mut servers = self
            .servers
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD poll")?;
        // Retire unused native transports at the next owner turn. An immediate
        // formula replacement can first connect its next topic. An idle owner
        // still disconnects completed generators before polling their servers.
        let retired = if retire_unused {
            Self::disconnect_inactive(&mut state, &mut servers)
        } else {
            Ok(())
        };
        let result = servers.poll(|id, value| match publish(&mut state, id, value) {
            0 => Ok(()),
            code => Err(code),
        });
        // The values that did arrive stay queued for the next poll.
        retired?;
        checked(result.err().unwrap_or(0), "refresh")?;
        if let Some(why) = state.failure.take() {
            return Err(why);
        }
        state.initial_values.clear();
        Ok(std::mem::take(&mut state.updates))
    }
    /// Retire and disconnect immediately when no replacement evaluation follows.
    pub fn disconnect_caller(
        &self,
        providers: &BTreeSet<RtdProvider>,
        caller: CellKey,
    ) -> Result<Vec<(TopicKey, RtdLease)>, String> {
        let retired = self.begin_replacement(providers, caller)?;
        self.finish_replacement(providers, caller)?;
        Ok(retired)
    }
    /// End the bounded replacement attempt, including a constant or failed replacement.
    pub fn finish_replacement(
        &self,
        providers: &BTreeSet<RtdProvider>,
        caller: CellKey,
    ) -> Result<(), String> {
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD replacement completion")?;
        let mut servers = self
            .servers
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD replacement completion")?;
        let mut first = Ok(());
        let mut index = 0;
        while index < state.pending_disconnects.len() {
            let pending = &state.pending_disconnects[index];
            if pending.caller == caller {
                let transport = pending.topic.transport;
                let ended = servers.disconnect(transport).err().unwrap_or(0);
                first = first.and(checked(ended, "replacement disconnect"));
                state.pending_disconnects.remove(index);
            } else {
                index += 1;
            }
        }
        state
            .replacement_calls
            .retain(|call| call.caller != caller || !providers.contains(&call.provider));
        let retained: BTreeSet<_> = state
            .replacement_calls
            .iter()
            .flat_map(|call| call.inputs.iter().copied())
            .collect();
        state.renewed_inputs.retain(|old, _| retained.contains(old));
        first
    }
    /// Retire logical inputs after the edit commits. Finish the replacement after its
    /// evaluation attempt ends, so a new native topic can connect before the old one leaves.
    pub fn begin_replacement(
        &self,
        providers: &BTreeSet<RtdProvider>,
        caller: CellKey,
    ) -> Result<Vec<(TopicKey, RtdLease)>, String> {
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD disconnect")?;
        state.connector_reads.remove(&caller);
        state
            .replacement_calls
            .retain(|call| call.caller != caller || !providers.contains(&call.provider));
        let calls = state
            .declarations
            .iter()
            .filter_map(|(&id, call)| {
                (call.caller == caller && providers.contains(&call.provider)).then_some(id)
            })
            .collect::<Vec<_>>();
        for id in calls {
            let call = state.declarations.remove(&id).unwrap();
            state.replacement_calls.push(call);
        }
        let ids = state
            .topics
            .iter_mut()
            .filter_map(|(&id, topic)| {
                topic.callers.remove(&caller);
                topic.active_callers.remove(&caller);
                topic.callers.is_empty().then_some(id)
            })
            .collect::<Vec<_>>();
        let mut retired = Vec::new();
        for id in ids {
            let topic = state.topics.remove(&id).unwrap();
            let key = topic.key.clone();
            if state.by_key.get(&key) == Some(&id) {
                state.by_key.remove(&key);
            }
            state.transports.remove(&topic.transport);
            if topic.connected {
                state.pending_disconnects.push(PendingDisconnect {
                    caller,
                    subscription: id,
                    topic,
                });
            }
            state.updates.retain(|value| value.lease.0 != id);
            state.initial_values.remove(&id);
            retired.push((key, RtdLease(id)));
        }
        Ok(retired)
    }
    /// Reconcile only after this cell has a successful producing certificate and
    /// no live evaluation. Reused certificates keep their recorded declarations;
    /// aborted or skipped native calls cannot keep a transport connected.
    pub fn reconcile_evaluation(
        &self,
        providers: &BTreeSet<RtdProvider>,
        caller: CellKey,
        invocations: &BTreeSet<u64>,
    ) -> Result<(), String> {
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD evaluation reconciliation")?;
        state.declarations.retain(|id, call| {
            call.caller != caller || !providers.contains(&call.provider) || invocations.contains(id)
        });
        state.release_undeclared(caller);
        Ok(())
    }
    /// The cells that keep topics connected.
    pub fn callers(&self) -> BTreeSet<CellKey> {
        self.state.borrow().topics.values().flat_map(|topic| topic.active_callers.iter().copied()).collect()
    }
    /// The topics in use that have given no answer yet, whatever the cells that read them show: a formula can catch the
    /// #N/A that stands there until then. Excel-DNA's server gives its asynchronous functions a number at once, which only
    /// counts their answers, so a topic whose function still gives #N/A counts too. `calls` are the calls on which the
    /// cells' values rest now: an earlier one of the same cell says nothing any more.
    pub fn unanswered(&self, calls: &BTreeSet<u64>) -> usize {
        let state = self.state.borrow();
        let asked: BTreeSet<u64> = state.declarations.iter().filter(|(id, call)| call.waits && calls.contains(id)).flat_map(|(_, call)| call.subscriptions.iter().copied()).collect();
        state.topics.iter()
            .filter(|(id, topic)| !topic.active_callers.is_empty() && (asked.contains(id) || crate::no_answer_yet(&topic.last_value)))
            .count()
    }
    /// What `caller`'s current value rests on, whichever functions its formula calls: its native calls and the
    /// topics it read. Other topics no longer count it, and the next idle poll disconnects those nobody reads. Under
    /// the same conditions as [`Self::reconcile_evaluation`].
    pub fn keep_reads(
        &self,
        caller: CellKey,
        invocations: &BTreeSet<u64>,
        leases: &BTreeSet<RtdLease>,
    ) -> Result<(), String> {
        let mut state =
            self.state.try_borrow_mut().map_err(|_| "dc-snz.23: reentrant RTD evaluation reconciliation")?;
        state.declarations.retain(|id, call| call.caller != caller || invocations.contains(id));
        if let Some(read) = state.connector_reads.get_mut(&caller) {
            read.retain(|id| leases.contains(&RtdLease(*id)));
        }
        state.release_undeclared(caller);
        Ok(())
    }
    pub fn subscriptions(&self) -> usize {
        self.state.borrow().topics.len()
    }
    /// Forgets the topics that were disconnected and that neither a formula's value (`read`) nor a native call rests on,
    /// for the owner to retire each. Without this every topic that there ever was stays.
    pub fn take_unread(&self, read: &dyn Fn(&TopicKey, RtdLease) -> bool) -> Vec<(TopicKey, RtdLease)> {
        let Ok(mut state) = self.state.try_borrow_mut() else { return Vec::new() };
        let state = &mut *state;
        let held: BTreeSet<u64> = state.declarations.values().chain(&state.replacement_calls)
            .flat_map(|call| call.inputs.iter().chain(&call.subscriptions))
            .flat_map(|id| [Some(*id), state.renewed_inputs.get(id).copied()]).flatten()
            .chain(state.updates.iter().map(|input| input.lease.0)).collect();
        let over: Vec<u64> = state.topics.iter()
            .filter(|(id, topic)| {
                !topic.connected && topic.active_callers.is_empty() && !held.contains(id) && !read(&topic.key, RtdLease(**id))
            })
            .map(|(id, _)| *id).collect();
        over.into_iter().filter_map(|id| {
            let topic = state.topics.remove(&id)?;
            if state.by_key.get(&topic.key) == Some(&id) {
                state.by_key.remove(&topic.key);
            }
            state.initial_values.remove(&id);
            Some((topic.key, RtdLease(id)))
        }).collect()
    }
    /// How many topics are connected to a server now (a retired topic held for a replacement counts).
    pub fn connected_topics(&self) -> usize {
        let state = self.state.borrow();
        state
            .topics
            .values()
            .filter(|topic| topic.connected)
            .count()
            + state.pending_disconnects.len()
    }
    /// Observed native inputs the owner must admit before declaring calculation complete.
    pub fn has_pending_inputs(&self) -> bool {
        !self.state.borrow().updates.is_empty()
    }
    fn disconnect_inactive(state: &mut State, servers: &mut RtdServers) -> Result<(), String> {
        let retained: BTreeSet<_> = state
            .replacement_calls
            .iter()
            .flat_map(|call| call.inputs.iter().copied())
            .map(|id| state.renewed_inputs.get(&id).copied().unwrap_or(id))
            .chain(state.updates.iter().map(|input| input.lease.0))
            .collect();
        let ids: Vec<_> = state
            .topics
            .iter()
            .filter_map(|(&id, topic)| {
                (topic.connected && topic.active_callers.is_empty() && !retained.contains(&id))
                    .then_some(id)
            })
            .collect();
        let mut first = Ok(());
        for id in ids {
            let ended = servers.disconnect(state.topics[&id].transport).err().unwrap_or(0);
            first = first.and(checked(ended, "disconnect"));
            let topic = state.topics.get_mut(&id).unwrap();
            topic.connected = false;
            let transport = topic.transport;
            state.transports.remove(&transport);
        }
        first
    }
}
impl std::fmt::Debug for RtdClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RtdClient").finish_non_exhaustive()
    }
}
/// The owner's connector over this client: join or start the topic's one connection. The
/// connect-time value is provisional until the owner admits it as its sequence.
impl RtdConnector for RtdClient {
    fn connect(
        &self,
        topic: &TopicKey,
        caller: CellKey,
        declared: bool,
    ) -> Result<RtdConnection, String> {
        let lease = RtdService::subscribe(self, caller, topic)?;
        if declared && let Ok(mut state) = self.state.try_borrow_mut() {
            state
                .connector_reads
                .entry(caller)
                .or_default()
                .insert(lease.0);
        }
        Ok(RtdConnection {
            lease,
            provisional: RtdService::initial_value(self, topic, lease),
        })
    }
}
impl RtdService for RtdClient {
    fn initial_value(&self, topic: &TopicKey, lease: RtdLease) -> Option<(u64, CalcValue)> {
        let state = self.state.borrow();
        (state.topics.get(&lease.0)?.key == *topic)
            .then(|| state.initial_values.get(&lease.0).cloned())
            .flatten()
    }
    fn subscriptions(&self, caller: CellKey) -> Vec<RtdLease> {
        self.state
            .borrow()
            .topics
            .iter()
            .filter_map(|(&id, topic)| {
                topic
                    .active_callers
                    .contains(&caller)
                    .then_some(RtdLease(id))
            })
            .collect()
    }
    fn has_live_servers(&self, module: usize) -> bool {
        let its = |server: &Server| server.object.module().is_none_or(|own| own == module);
        // A server that calls back while the client is at work is a live one.
        self.state.try_borrow().map_or(true, |state| state.close_failure.is_some())
            || self.servers.try_borrow().map_or(true, |servers| servers.servers.values().any(its))
    }
    fn end_calls(&self, providers: &BTreeSet<RtdProvider>) -> Result<(), String> {
        let mut state =
            self.state.try_borrow_mut().map_err(|_| "dc-snz.23: reentrant RTD declaration removal")?;
        state.replacement_calls.retain(|call| !providers.contains(&call.provider));
        let callers: BTreeSet<_> = state
            .declarations
            .values()
            .filter(|call| providers.contains(&call.provider))
            .map(|call| call.caller)
            .collect();
        state.declarations.retain(|_, call| !providers.contains(&call.provider));
        for caller in callers {
            state.release_undeclared(caller);
        }
        Ok(())
    }
    fn finish_call(
        &self,
        provider: RtdProvider,
        caller: CellKey,
        invocation: u64,
        arguments: &[CalcValue],
        declared: &[RtdLease],
        inputs: &[RtdLease],
        waits: bool,
    ) -> Result<(), String> {
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD declaration reconciliation")?;
        state.declarations.insert(
            invocation,
            Declaration {
                provider,
                caller,
                arguments: arguments.to_vec(),
                subscriptions: declared.iter().map(|lease| lease.0).collect(),
                inputs: inputs.iter().map(|lease| lease.0).collect(),
                waits: waits && !declared.is_empty(),
            },
        );
        Ok(())
    }

    fn cached_call_inputs(
        &self,
        provider: RtdProvider,
        caller: CellKey,
        arguments: &[CalcValue],
    ) -> Result<Vec<(TopicKey, RtdLease)>, String> {
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant cached RTD input renewal")?;
        if state.closed {
            return Err("dc-snz.23: RTD client is closed".into());
        }
        let matching: Vec<_> = state
            .declarations
            .values()
            .chain(state.replacement_calls.iter())
            // Only a call with inputs contributes below. Test that first: an add-in without
            // RTD declares every call too, and this runs once per call (dc-sr88m).
            .filter(|call| {
                !call.inputs.is_empty()
                    && call.provider == provider
                    && call.arguments.len() == arguments.len()
                    && call
                        .arguments
                        .iter()
                        .zip(arguments)
                        .all(|(a, b)| same_argument(a, b))
            })
            .collect();
        let own = matching.iter().any(|call| call.caller == caller);
        // A framework can return a shared native cache before this caller ever
        // receives xlfRtd. Keep the observed sibling inputs conservatively when
        // no own declaration exists; never infer an input from a UDF answer.
        let previous: BTreeSet<_> = matching
            .into_iter()
            .filter(|call| !own || call.caller == caller)
            .flat_map(|call| call.inputs.iter().copied())
            .collect();
        if !previous.is_empty() && arguments.iter().any(has_reference) {
            return Err(
                "dc-snz.23: cached RTD reference-argument dependencies are not modelled".into(),
            );
        }
        let mut inputs = BTreeSet::new();
        for old in previous {
            let current = state.renewed_inputs.get(&old).copied().unwrap_or(old);
            if let Some(topic) = state.topics.get_mut(&current) {
                // Disconnection does not retire an admitted logical input.
                topic.callers.insert(caller);
                inputs.insert(current);
                continue;
            }
            let Some(index) = state
                .pending_disconnects
                .iter()
                .position(|pending| pending.subscription == old)
            else {
                return Err(
                    "dc-snz.23: retired cached RTD input has no live replacement lease".into(),
                );
            };
            let id = state.next;
            state.next = state
                .next
                .checked_add(1)
                .filter(|n| *n <= i32::MAX as u64)
                .ok_or("dc-snz.23: RTD subscription identity exhausted")?;
            // This is a new logical key, whose first admitted cut is1. The old
            // key stays retired; reconnecting the same live key still advances.
            let sequence = 1;
            let mut topic = state.pending_disconnects.remove(index).topic;
            topic.callers.insert(caller);
            topic.sequence = sequence;
            let value = topic.last_value.clone();
            // Transfer the still-live native connection, never a retired native
            // transport. Queued old logical inputs were removed by the edit.
            // Its last observed signal gets a fresh logical lease and must pass
            // the same owner admission as ConnectData and RefreshData inputs.
            state.transports.insert(topic.transport, id);
            let key = topic.key.clone();
            state.by_key.entry(key.clone()).or_insert(id);
            state.topics.insert(id, topic);
            state.renewed_inputs.insert(old, id);
            state.updates.push(RtdInput {
                topic: key,
                lease: RtdLease(id),
                sequence,
                value,
            });
            inputs.insert(id);
        }
        let mut readable = Vec::with_capacity(inputs.len());
        for id in inputs {
            readable.push((state.topics[&id].key.clone(), RtdLease(id)));
        }
        Ok(readable)
    }

    fn subscribe(&self, caller: CellKey, key: &TopicKey) -> Result<RtdLease, String> {
        let (progid, strings) = (key.progid.as_str(), key.strings.as_slice());
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD subscription")?;
        if state.closed {
            return Err("dc-snz.23: RTD client is closed".into());
        }
        // One topic is one identity: the second cell (or add-in) on the same ProgID and strings
        // joins the connected topic and calls ConnectData no second time.
        let existing = state.by_key.get(key).copied();
        if let Some(id) = existing {
            let topic = state.topics.get_mut(&id).unwrap();
            if topic.connected {
                topic.callers.insert(caller);
                topic.active_callers.insert(caller);
                return Ok(RtdLease(id));
            }
        }
        // A completed transport can reconnect while an older producing input is
        // still leased. Keep its logical ID and advance, never rewind, its cut.
        let (id, sequence) = if let Some(id) = existing {
            (
                id,
                state.topics[&id]
                    .sequence
                    .checked_add(1)
                    .ok_or("dc-snz.23: RTD sequence exhausted")?,
            )
        } else {
            let id = state.next;
            state.next = state
                .next
                .checked_add(1)
                .filter(|n| *n <= i32::MAX as u64)
                .ok_or("dc-snz.23: RTD subscription identity exhausted")?;
            (id, 1)
        };
        let transport = state.next_transport;
        state.next_transport = state
            .next_transport
            .checked_add(1)
            .ok_or("dc-snz.23: RTD transport identity exhausted")?;
        if progid.contains('\0') || strings.iter().any(|s| s.contains('\0')) {
            return Err("dc-snz.23: RTD string contains NUL".into());
        }
        let mut servers = self
            .servers
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD subscription")?;
        let value = servers
            .connect(progid, transport, strings)
            .map_err(|code| format!("dc-snz.23: RTD connect: {code:#x}"))?;
        drop(servers);
        state.by_key.insert(key.clone(), id);
        let topic = state.topics.entry(id).or_insert_with(|| Topic {
            key: key.clone(),
            callers: BTreeSet::new(),
            active_callers: BTreeSet::new(),
            connected: false,
            transport,
            sequence: 0,
            last_value: CalcValue::empty(),
        });
        topic.callers.insert(caller);
        topic.active_callers.insert(caller);
        topic.connected = true;
        topic.transport = transport;
        topic.sequence = sequence;
        topic.last_value = value.clone();
        state.transports.insert(transport, id);
        state.initial_values.insert(id, (sequence, value.clone()));
        state.updates.push(RtdInput {
            topic: key.clone(),
            lease: RtdLease(id),
            sequence,
            value,
        });
        Ok(RtdLease(id))
    }
    fn close(&self) -> Result<(), String> {
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD close")?;
        if state.closed {
            return state.close_failure.clone().map_or(Ok(()), Err);
        }
        state.closed = true;
        let result = self
            .servers
            .try_borrow_mut()
            .map_err(|_| "dc-snz.23: reentrant RTD close")?
            .close();
        if let Err(why) = checked(result.err().unwrap_or(0), "terminate") {
            state.close_failure = Some(why.clone());
            return Err(why);
        }
        state.topics.clear();
        state.by_key.clear();
        state.connector_reads.clear();
        state.transports.clear();
        state.declarations.clear();
        state.replacement_calls.clear();
        state.renewed_inputs.clear();
        state.pending_disconnects.clear();
        state.updates.clear();
        state.initial_values.clear();
        Ok(())
    }
}
/// One RefreshData value for transport topic `id`: 0, or the HRESULT that stops the batch.
fn publish(state: &mut State, id: i32, value: &CalcValue) -> i32 {
    let subscription = state.transports.get(&id).copied();
    let pending = state
        .pending_disconnects
        .iter()
        .position(|pending| pending.topic.transport == id);
    let topic = if let Some(subscription) = subscription {
        state.topics.get_mut(&subscription)
    } else {
        pending.map(|index| &mut state.pending_disconnects[index].topic)
    };
    let Some(topic) = topic else {
        return 0;
    };
    let Some(sequence) = topic.sequence.checked_add(1) else {
        state.failure = Some("dc-snz.23: RTD sequence exhausted".into());
        return E_FAIL;
    };
    topic.sequence = sequence;
    topic.last_value = value.clone();
    // A live connection held for replacement can still deliver a signal. Keep
    // the observation, but never publish it to the retired logical subscription.
    let Some(subscription) = subscription else {
        return 0;
    };
    state.updates.push(RtdInput {
        topic: topic.key.clone(),
        lease: RtdLease(subscription),
        sequence,
        value: value.clone(),
    });
    0
}
impl Drop for RtdClient {
    fn drop(&mut self) {
        let _ = RtdService::close(self);
    }
}

/// A value an add-in hands across the C ABI, as the VARIANT it would be over COM.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct RtdValue {
    pub vt: i32,
    pub reserved: i32,
    pub number: f64,
    pub text: *const u16,
    pub length: i32,
    pub reserved2: i32,
}
/// The longest text that is taken from a server, far past what a cell can hold.
const MOST_UNITS: usize = 1 << 24;
/// The most values that one refresh can bring.
const MOST_VALUES: usize = 1 << 22;

/// The COM transport's value rule (calc-com-host `values::from_variant`, `flatten`), for a value
/// that crossed as [`RtdValue`].
///
/// # Safety
/// `value.text` points at `value.length` readable UTF-16 units when `vt` is VT_BSTR.
pub unsafe fn rtd_value(value: &RtdValue) -> Result<CalcValue, i32> {
    use calc_value::WorksheetErrorCode as E;
    const VT_ARRAY: i32 = 0x2000;
    if value.vt & VT_ARRAY != 0 {
        return Ok(CalcValue::error(E::NA));
    }
    let number = |n: f64| {
        if n.is_finite() {
            Ok(CalcValue::number(n))
        } else {
            Err(E_INVALIDARG)
        }
    };
    match value.vt {
        0 | 1 => Ok(CalcValue::empty()),
        11 => Ok(CalcValue::logical(value.number != 0.0)),
        // I2, I4, R4, R8, I1, UI1, UI2, UI4, INT, UINT
        2 | 3 | 4 | 5 | 16 | 17 | 18 | 19 | 22 | 23 => number(value.number),
        // CY, DATE and DECIMAL: Excel gives the cell and `XlCall.RTD` a plain number, a date its
        // serial number (Excel 16.0.20625, 25 Dec 2026). A CY crosses as its amount.
        6 | 7 | 14 => number(value.number),
        8 => {
            let length = usize::try_from(value.length).map_err(|_| E_INVALIDARG)?;
            let units = if length == 0 {
                Vec::new()
            } else if value.text.is_null() {
                return Err(E_POINTER);
            } else if length > MOST_UNITS {
                return Err(E_INVALIDARG);
            } else {
                (0..length).map(|at| unsafe { value.text.add(at).read_unaligned() }).collect()
            };
            Ok(CalcValue::text(
                calc_value::ExcelText::from_utf16_code_units(units),
            ))
        }
        10 => {
            let scode = value.number as i64 as i32;
            if scode == DISP_E_PARAMNOTFOUND {
                return Err(DISP_E_TYPEMISMATCH);
            }
            Ok(CalcValue::error(match scode & 0xffff {
                2000 => E::Null,
                2007 => E::Div0,
                2015 => E::Value,
                2023 => E::Ref,
                2029 => E::Name,
                2036 => E::Num,
                2042 => E::NA,
                2043 => E::GettingData,
                _ => return Err(DISP_E_TYPEMISMATCH),
            }))
        }
        _ => Err(DISP_E_TYPEMISMATCH),
    }
}

/// Servers from the loaded add-ins' `DnaCalcRtd*` exports (module doc). Each ProgID is offered
/// to the add-ins in load order; the first that answers with a handle serves it.
pub(crate) struct XllServers {
    pub(crate) state: std::rc::Weak<RefCell<crate::native::State>>,
}
type Sink = unsafe extern "C" fn(*mut std::ffi::c_void, i32, i32, *const RtdValue) -> i32;
#[repr(C)]
struct Events {
    context: *const RtdNotices,
    update_notify: unsafe extern "C" fn(*const RtdNotices),
    heartbeat_interval: unsafe extern "C" fn(*const RtdNotices) -> i32,
    set_heartbeat_interval: unsafe extern "C" fn(*const RtdNotices, i32) -> i32,
    disconnect: unsafe extern "C" fn(*const RtdNotices),
}
unsafe extern "C" fn events_update_notify(notices: *const RtdNotices) {
    if let Some(notices) = unsafe { notices.as_ref() } {
        notices.update_notify();
    }
}
unsafe extern "C" fn events_heartbeat_interval(notices: *const RtdNotices) -> i32 {
    unsafe { notices.as_ref() }.map_or(0, RtdNotices::heartbeat_interval)
}
unsafe extern "C" fn events_set_heartbeat_interval(notices: *const RtdNotices, value: i32) -> i32 {
    match unsafe { notices.as_ref() } {
        Some(notices) => notices.set_heartbeat_interval(value).err().unwrap_or(0),
        None => E_POINTER,
    }
}
unsafe extern "C" fn events_disconnect(notices: *const RtdNotices) {
    if let Some(notices) = unsafe { notices.as_ref() } {
        notices.disconnect();
    }
}
struct Entries {
    start: unsafe extern "C" fn(i64, *const Events, *mut i32) -> i32,
    connect:
        unsafe extern "C" fn(i64, i32, *const *const u16, i32, Sink, *mut std::ffi::c_void) -> i32,
    refresh: unsafe extern "C" fn(i64, Sink, *mut std::ffi::c_void, *mut i32) -> i32,
    disconnect: unsafe extern "C" fn(i64, i32) -> i32,
    heartbeat: unsafe extern "C" fn(i64, *mut i32) -> i32,
    terminate: unsafe extern "C" fn(i64) -> i32,
}
struct XllServer {
    // The module stays loaded while its server runs (XllHost refuses removal until then).
    module: std::rc::Rc<crate::native::Module>,
    handle: i64,
    entries: Entries,
    /// Other add-ins that answer from the same export, of a library they share. Which of them the
    /// server belongs to can't be seen, so all of them stay while it runs.
    sharing: Vec<std::rc::Rc<crate::native::Module>>,
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
impl RtdServerSource for XllServers {
    fn create(&mut self, progid: &str) -> Result<Box<dyn RtdServerObject>, i32> {
        let state = self.state.upgrade().ok_or(CO_E_OBJNOTCONNECTED)?;
        let modules = state.borrow().modules.clone();
        let name = wide(progid);
        for module in &modules {
            let Ok(address) = module.address("DnaCalcRtdCreate") else {
                continue;
            };
            // ubs:ignore -- the module doc's fixed ABI; the export comes from the leased module.
            let create: unsafe extern "C" fn(*const u16) -> i64 =
                unsafe { std::mem::transmute(address) };
            // All of them before the server is made: one that can't be driven can't be ended either.
            let entry = |name: &str| module.address(name).map_err(|_| E_UNEXPECTED);
            // ubs:ignore -- each export has the module doc's fixed ABI and comes from the leased module.
            let entries = unsafe {
                Entries {
                    start: std::mem::transmute::<usize, _>(entry("DnaCalcRtdServerStart")?),
                    connect: std::mem::transmute::<usize, _>(entry("DnaCalcRtdConnectData")?),
                    refresh: std::mem::transmute::<usize, _>(entry("DnaCalcRtdRefreshData")?),
                    disconnect: std::mem::transmute::<usize, _>(entry("DnaCalcRtdDisconnectData")?),
                    heartbeat: std::mem::transmute::<usize, _>(entry("DnaCalcRtdHeartbeat")?),
                    terminate: std::mem::transmute::<usize, _>(entry("DnaCalcRtdServerTerminate")?),
                }
            };
            let handle = unsafe { create(name.as_ptr()) };
            if handle == 0 {
                continue;
            }
            let sharing: Vec<_> = modules
                .iter()
                .filter(|other| !std::rc::Rc::ptr_eq(other, module) && other.address("DnaCalcRtdCreate") == Ok(address))
                .cloned()
                .collect();
            return Ok(Box::new(XllServer {
                module: module.clone(),
                handle,
                entries,
                sharing,
            }));
        }
        Err(REGDB_E_CLASSNOTREG)
    }
}
/// The sink a ConnectData or RefreshData export calls once per value.
unsafe extern "C" fn collect(
    context: *mut std::ffi::c_void,
    status: i32,
    topic: i32,
    value: *const RtdValue,
) -> i32 {
    if context.is_null() {
        return E_POINTER;
    }
    let columns = unsafe { &mut *context.cast::<Vec<RefreshColumn>>() };
    if columns.len() >= MOST_VALUES {
        return E_INVALIDARG;
    }
    columns.push(if status != 0 {
        Err(status)
    } else if value.is_null() {
        Err(E_POINTER)
    } else {
        // A server that isn't ours need not align it.
        let value = unsafe { value.read_unaligned() };
        Ok((topic, unsafe { rtd_value(&value) }))
    });
    0
}
fn hresult(code: i32) -> Result<(), i32> {
    if code < 0 { Err(code) } else { Ok(()) }
}
impl RtdServerObject for XllServer {
    fn module(&self) -> Option<usize> {
        self.sharing.is_empty().then_some(self.module.handle as usize)
    }
    fn server_start(&mut self, notices: &Arc<RtdNotices>) -> Result<i32, i32> {
        // An add-in thread may still ring after ServerTerminate. So the table and the notices are
        // leaked on purpose, and the module with that thread's code stays until the process ends.
        for module in self.sharing.iter().chain([&self.module]) {
            module.async_issued.set(true);
        }
        let events: &'static Events = Box::leak(Box::new(Events {
            context: Arc::into_raw(notices.clone()),
            update_notify: events_update_notify,
            heartbeat_interval: events_heartbeat_interval,
            set_heartbeat_interval: events_set_heartbeat_interval,
            disconnect: events_disconnect,
        }));
        let mut started = 0;
        hresult(unsafe { (self.entries.start)(self.handle, events, &mut started) })?;
        Ok(started)
    }
    fn connect_data(
        &mut self,
        topic: i32,
        strings: &[String],
    ) -> Result<Result<CalcValue, i32>, i32> {
        let wide: Vec<Vec<u16>> = strings.iter().map(|s| wide(s)).collect();
        let pointers: Vec<*const u16> = wide.iter().map(|s| s.as_ptr()).collect();
        let mut columns: Vec<RefreshColumn> = Vec::new();
        let count = i32::try_from(pointers.len()).map_err(|_| E_INVALIDARG)?;
        hresult(unsafe {
            (self.entries.connect)(
                self.handle,
                topic,
                pointers.as_ptr(),
                count,
                collect,
                (&mut columns as *mut Vec<RefreshColumn>).cast(),
            )
        })?;
        match columns.pop() {
            Some(Ok((_, value))) if columns.is_empty() => Ok(value),
            Some(Err(status)) if columns.is_empty() => Ok(Err(status)),
            _ => Err(E_UNEXPECTED),
        }
    }
    fn refresh_data(&mut self) -> Result<Vec<RefreshColumn>, i32> {
        let mut columns: Vec<RefreshColumn> = Vec::new();
        let mut count = 0;
        hresult(unsafe {
            (self.entries.refresh)(
                self.handle,
                collect,
                (&mut columns as *mut Vec<RefreshColumn>).cast(),
                &mut count,
            )
        })?;
        if usize::try_from(count).ok() != Some(columns.len()) {
            return Err(DISP_E_TYPEMISMATCH);
        }
        Ok(columns)
    }
    fn disconnect_data(&mut self, topic: i32) -> Result<(), i32> {
        hresult(unsafe { (self.entries.disconnect)(self.handle, topic) })
    }
    fn heartbeat(&mut self) -> Result<i32, i32> {
        let mut alive = 0;
        hresult(unsafe { (self.entries.heartbeat)(self.handle, &mut alive) })?;
        Ok(alive)
    }
    fn server_terminate(&mut self) -> Result<(), i32> {
        hresult(unsafe { (self.entries.terminate)(self.handle) })
    }
}

#[cfg(test)]
mod tests;

//! Stand-ins for the add-ins the engine corpus's asynchronous cases name in `"xll"` (bead
//! dc-iiv5d). The replay runs where no XLL can be loaded (Linux, and any machine without the
//! built add-ins), so the add-in itself is replaced by a model of it and everything from the
//! callable table inwards is the product:
//!
//! - stand-in: the add-in's functions (what they answer and after how long), the delivery of an
//!   asynchronous return, the RTD server and the owner's bookkeeping of which topics are still
//!   read (the desktop applications' `calc_addin_host::RtdClient`);
//! - product, through the seams the applications use: `HostSession::set_user_functions` (the
//!   callable table an add-in's registrations go into), `UserFunctionStep::Awaiting` and
//!   `HostState::pending_async` / `HostSession::complete_async` (the P07 token route),
//!   `calc_func::read_rtd_call` (the one rule an XLL's `xlfRtd` and the typed `RTD` share),
//!   `HostSession::set_rtd_connector`, `update_rtd` and `retire_rtd`.
//!
//! Time passes only where the script says so. An asynchronous call answers after its delay; the
//! replay delivers the returns that are out before a step's state is read, the earliest first,
//! because read through COM Excel shows every step with the calls returned (measured for the
//! case `async-xll`: the property put comes back after them). The RTD server's update is taken
//! in the first `["wait", ms]` step that ends at least Excel's throttle interval after the
//! server's notification.
//!
//! `ww8-async` is the P07 probe add-in
//! (`crates/calc-engine/tests/fixtures/excel-calc-probes/P07/native-async.cpp`): `AsyncUI(value,
//! ms)` registered `>BBX`, `XBefore(value)` and `XAfter(value)` registered `BB`. `x5` is the X5
//! reference add-in (`crates/calc-xll-reference/native/owned.cpp`): `X5.RtdValue()` registered
//! `Q#` calls `xlfRtd(<its ProgID>, "", "numeric")`; its server answers `ConnectData` with 1 and
//! a quarter of a second later holds 42 and calls `UpdateNotify`; it ends with its last topic.

use calc_fml::CallableProvider;
use calc_func::{
    UserFunction, UserFunctionContext, UserFunctionInvocation, UserFunctionStep,
    UserInvocationFrame, read_rtd_call,
};
use calc_host::value::{CalcValue, CellKey, ExcelText, WorksheetErrorCode};
use calc_host::{
    AsyncDisposition, CallableTable, HostSession, HostState, ProjectedValue, ProjectionRequest,
    RtdConnection, RtdConnector, RtdDisposition, RtdLease, TopicKey, project,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// The add-in ids a case's `"xll"` member may name.
const ASYNC_ADDIN: &str = "ww8-async";
const RTD_ADDIN: &str = "x5";
/// The ProgID the X5 add-in registers is `DnaCalc.X5.<process id>`; one fixed name stands for it.
const X5_PROGID: &str = "DnaCalc.X5.Replay";
const X5_TOPIC: &str = "numeric";
/// The X5 server: `ConnectData` answers 1; 250 ms later it holds 42 and notifies.
const X5_FIRST: f64 = 1.0;
const X5_SECOND: f64 = 42.0;
const X5_NOTIFY_MS: u64 = 250;
/// Excel's default `Application.RTD.ThrottleInterval`: it takes a notified update at most this
/// long after the notification.
const THROTTLE_MS: u64 = 2_000;

/// One connected RTD topic of the stand-in server.
#[derive(Clone, Debug, PartialEq)]
struct Connection {
    lease: RtdLease,
    /// `ConnectData`'s value while the host has not admitted it; every reader of the step that
    /// connected is shown it, as the applications' client shows its initial value.
    initial: Option<CalcValue>,
    /// When the server's one update can be taken (its notification plus the throttle interval);
    /// `None` once the replay delivered it.
    update_at: Option<u64>,
}

/// What a case's stand-ins share: the time since the open in milliseconds, the asynchronous
/// calls that are out and the RTD server's connections.
#[derive(Debug, Default)]
pub(crate) struct AddIns {
    now: Cell<u64>,
    next_request: Cell<u64>,
    /// Request identity to when the call answers and what it answers.
    calls: RefCell<BTreeMap<u64, (u64, CalcValue)>>,
    next_lease: Cell<u64>,
    connections: RefCell<BTreeMap<TopicKey, Connection>>,
    rtd: bool,
}

/// A registered `B` argument as Excel passes it: a number, a logical as 1 or 0, an empty cell as
/// 0. Excel answers `#VALUE!` without entering the function for an error (measured: case
/// `async-xll`, state 21) and for what is no number; text is not modelled here (a typed refusal).
fn double_argument(
    value: &CalcValue,
    context: &mut dyn UserFunctionContext,
) -> Result<Result<f64, CalcValue>, String> {
    let value = match value.as_reference() {
        Some(reference) => context.argument_values_of(reference)?,
        None => value.clone(),
    };
    let refused = Err(CalcValue::error(WorksheetErrorCode::Value));
    Ok(if let Some(number) = value.as_number() {
        Ok(number)
    } else if let Some(logical) = value.as_logical() {
        Ok(f64::from(u8::from(logical)))
    } else if value.is_empty() || value.is_missing() {
        Ok(0.0)
    } else if value.as_error().is_some() || value.as_array().is_some() {
        refused
    } else if value.as_text().is_some() {
        return Err(context.refuse_by(
            "a text argument to an add-in stand-in of the engine corpus",
            "dc-iiv5d",
        ));
    } else {
        refused
    })
}

/// `XBefore(value)` and `XAfter(value)`: the argument, as a number.
#[derive(Debug)]
struct Echo;

impl UserFunction for Echo {
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        Err("the stand-in reads its argument through its caller's context".to_owned())
    }

    fn call_with_context(
        &self,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        let [value] = arguments else {
            return Ok(CalcValue::error(WorksheetErrorCode::Value));
        };
        Ok(match double_argument(value, context)? {
            Ok(number) => CalcValue::number(number),
            Err(shown) => shown,
        })
    }
}

/// `AsyncUI(value, ms)`: answers `value` after `ms` milliseconds.
#[derive(Debug)]
struct AsyncUi(Rc<AddIns>);

/// One call of [`AsyncUi`]: what it answers at once (an argument Excel refuses), or what it asks
/// for and then the request it waits on.
#[derive(Debug)]
struct AsyncUiCall {
    addins: Rc<AddIns>,
    arguments: Result<(f64, f64), CalcValue>,
    request: Option<u64>,
}

impl UserFunction for AsyncUi {
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        Err("AsyncUI runs only as a cooperative activation".to_owned())
    }

    fn begin_call(
        &self,
        arguments: &[CalcValue],
        _: UserInvocationFrame,
        context: &mut dyn UserFunctionContext,
    ) -> Result<Option<Box<dyn UserFunctionInvocation>>, String> {
        let arguments = match arguments {
            [value, delay] => match (
                double_argument(value, context)?,
                double_argument(delay, context)?,
            ) {
                (Ok(value), Ok(delay)) => Ok((value, delay)),
                (Err(shown), _) | (_, Err(shown)) => Err(shown),
            },
            _ => Err(CalcValue::error(WorksheetErrorCode::Value)),
        };
        Ok(Some(Box::new(AsyncUiCall {
            addins: self.0.clone(),
            arguments,
            request: None,
        })))
    }
}

impl UserFunctionInvocation for AsyncUiCall {
    fn resume(
        &mut self,
        context: &mut dyn UserFunctionContext,
        _: u64,
    ) -> Result<UserFunctionStep, String> {
        if let Some(request) = self.request {
            return match context.take_async_result(request) {
                Some(value) => Ok(UserFunctionStep::Complete(value)),
                None => Err("AsyncUI resumed without its return".to_owned()),
            };
        }
        let (value, delay) = match &self.arguments {
            Ok(arguments) => *arguments,
            Err(shown) => return Ok(UserFunctionStep::Complete(shown.clone())),
        };
        let addins = &self.addins;
        let request = addins.next_request.get() + 1;
        addins.next_request.set(request);
        // The add-in sleeps `(DWORD)delay` milliseconds on its own thread, then returns.
        let delay = if delay.is_finite() && delay > 0.0 {
            delay.min(f64::from(u32::MAX)) as u64
        } else {
            0
        };
        addins.calls.borrow_mut().insert(
            request,
            (addins.now.get() + delay, CalcValue::number(value)),
        );
        self.request = Some(request);
        Ok(UserFunctionStep::Awaiting { request })
    }
}

/// `X5.RtdValue()`: the add-in's `xlfRtd` call, through the one RTD rule.
#[derive(Debug)]
struct RtdValue;

impl UserFunction for RtdValue {
    fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
        Err("X5.RtdValue reads its topic through its caller's context".to_owned())
    }

    fn call_with_context(
        &self,
        _: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
        let arguments = [text(X5_PROGID), text(""), text(X5_TOPIC)];
        Ok(read_rtd_call(context, &arguments, false)?.value)
    }
}

/// The owner's connector over the stand-in server: join the topic's connection or start it.
#[derive(Debug)]
struct Connector(Rc<AddIns>);

impl RtdConnector for Connector {
    fn connect(&self, topic: &TopicKey, _: CellKey, _: bool) -> Result<RtdConnection, String> {
        let addins = &self.0;
        let mut connections = addins.connections.borrow_mut();
        let held = connections.entry(topic.clone()).or_insert_with(|| {
            let lease = addins.next_lease.get() + 1;
            addins.next_lease.set(lease);
            Connection {
                lease: RtdLease(lease),
                initial: Some(CalcValue::number(X5_FIRST)),
                update_at: Some(addins.now.get() + X5_NOTIFY_MS + THROTTLE_MS),
            }
        });
        Ok(RtdConnection {
            lease: held.lease,
            provisional: held.initial.clone().map(|value| (1, value)),
        })
    }
}

impl AddIns {
    /// Registers the stand-ins of the add-ins `ids` name with the session. `None` when the case
    /// names none; the error names an add-in the replay has no stand-in for.
    pub(super) fn install(
        session: &mut HostSession,
        ids: &[String],
    ) -> Result<Option<Rc<AddIns>>, String> {
        if ids.is_empty() {
            return Ok(None);
        }
        if let Some(unknown) = ids
            .iter()
            .find(|id| id.as_str() != ASYNC_ADDIN && id.as_str() != RTD_ADDIN)
        {
            return Err(format!(
                "the replay has no stand-in for the add-in {unknown:?}"
            ));
        }
        let rtd = ids.iter().any(|id| id == RTD_ADDIN);
        let addins = Rc::new(AddIns {
            rtd,
            ..AddIns::default()
        });
        let mut functions = CallableTable::new();
        // As `calc_xll_host::XllHost::functions_for_workbook` registers a loaded XLL's functions:
        // under the name and under Excel's stored spelling `_xll.<name>`, both the one adapter.
        let mut register = |name: &str, function: Rc<dyn UserFunction>| {
            [name.to_owned(), format!("_xll.{name}")]
                .iter()
                .try_for_each(|spelling| {
                    functions.register_provider(
                        CallableProvider::Xll,
                        None,
                        spelling,
                        function.clone(),
                        None,
                    )
                })
                .map_err(|error| format!("the stand-in {name} was not registered: {error}"))
        };
        if ids.iter().any(|id| id == ASYNC_ADDIN) {
            register("AsyncUI", Rc::new(AsyncUi(addins.clone())))?;
            register("XBefore", Rc::new(Echo))?;
            register("XAfter", Rc::new(Echo))?;
        }
        if rtd {
            register("X5.RtdValue", Rc::new(RtdValue))?;
        }
        session.set_user_functions(functions);
        if rtd {
            session.set_rtd_connector(Rc::new(Connector(addins.clone())));
        }
        Ok(Some(addins))
    }

    /// Delivers the return of the asynchronous call that answers first, of those the session
    /// waits for, and moves the time to its answer. `Ok(false)` when the session waits for none.
    pub(super) fn deliver_return(&self, session: &mut HostSession) -> Result<bool, String> {
        let tokens = session.host().pending_async();
        if tokens.is_empty() {
            self.calls.borrow_mut().clear();
            return Ok(false);
        }
        let waited: BTreeSet<u64> = tokens.iter().map(|token| token.request).collect();
        // A call whose formula was edited or recalculated meanwhile has no token any more: the
        // add-in's return to it is dropped, as Excel drops a return to a handle it gave up.
        self.calls
            .borrow_mut()
            .retain(|request, _| waited.contains(request));
        let first = self
            .calls
            .borrow()
            .iter()
            .min_by_key(|(request, (due, _))| (*due, **request))
            .map(|(request, (due, value))| (*request, *due, value.clone()));
        let Some((request, due, value)) = first else {
            return Err(format!(
                "the calculation waits for {} asynchronous returns no stand-in owes",
                tokens.len()
            ));
        };
        let token = tokens
            .iter()
            .find(|token| token.request == request)
            .expect("the call was kept because a token waits for it");
        self.now.set(self.now.get().max(due));
        self.calls.borrow_mut().remove(&request);
        match session.complete_async(token, value) {
            AsyncDisposition::Accepted => Ok(true),
            other => Err(format!(
                "the return of the asynchronous call {request} was not admitted: {other:?}"
            )),
        }
    }

    /// Lets `ms` milliseconds pass and hands the session the RTD updates that can be taken by
    /// then. Returns whether any was admitted (the caller then settles the calculation).
    pub(super) fn wait(&self, session: &mut HostSession, ms: u64) -> Result<bool, String> {
        self.now.set(self.now.get().saturating_add(ms));
        let now = self.now.get();
        let due: Vec<(TopicKey, RtdLease)> = self
            .connections
            .borrow()
            .iter()
            .filter(|(_, held)| held.update_at.is_some_and(|at| at <= now))
            .map(|(topic, held)| (topic.clone(), held.lease))
            .collect();
        let mut admitted = false;
        for (topic, lease) in due {
            if let Some(held) = self.connections.borrow_mut().get_mut(&topic) {
                held.update_at = None;
            }
            match session.update_rtd(topic, lease, 2, CalcValue::number(X5_SECOND)) {
                RtdDisposition::Accepted => admitted = true,
                other => {
                    return Err(format!(
                        "the RTD server's update was not admitted: {other:?}"
                    ));
                }
            }
        }
        Ok(admitted)
    }

    /// After a step's calculation: notes which `ConnectData` values the host admitted, and ends
    /// the connection of every topic no formula's result reads any more (the server ends with
    /// its last topic, so a later connection starts anew).
    pub(super) fn reconcile(&self, session: &mut HostSession) -> Result<(), String> {
        if !self.rtd {
            return Ok(());
        }
        for admission in session.take_rtd_admissions() {
            if let Some(held) = self.connections.borrow_mut().get_mut(&admission.topic)
                && held.lease == admission.lease
            {
                held.initial = None;
            }
        }
        if self.connections.borrow().is_empty() {
            return Ok(());
        }
        let read = topics_read(session.host())?;
        let ended: Vec<(TopicKey, RtdLease)> = self
            .connections
            .borrow()
            .iter()
            .filter(|(topic, held)| !read.contains(&((*topic).clone(), held.lease)))
            .map(|(topic, held)| (topic.clone(), held.lease))
            .collect();
        for (topic, lease) in ended {
            self.connections.borrow_mut().remove(&topic);
            match session.retire_rtd(topic, lease) {
                RtdDisposition::Accepted => {}
                other => return Err(format!("the RTD disconnect was not admitted: {other:?}")),
            }
        }
        Ok(())
    }
}

/// The topics the workbook's formula results read, each with the lease it was read at: of every
/// formula cell, its calculation's stamp (a stale cell's last calculation counts: Excel keeps a
/// topic connected while a formula that asked for it stands, calculated or not).
fn topics_read(host: &HostState) -> Result<BTreeSet<(TopicKey, RtdLease)>, String> {
    let cells: Vec<CellKey> = host
        .sheets()
        .iter()
        .flat_map(|sheet| host.formula_cells(sheet.id()))
        .collect();
    let page = project(host, &ProjectionRequest { cells }).map_err(|error| error.to_string())?;
    let mut read = BTreeSet::new();
    for cell in page.cells() {
        let calculation = match cell.value() {
            ProjectedValue::Calculated { calculation, .. } => Some(calculation),
            ProjectedValue::Stale(stale) => stale.last_calculation(),
            _ => None,
        };
        if let Some(stamp) = calculation.and_then(|calculation| calculation.stamp()) {
            read.extend(
                stamp
                    .reads
                    .external_inputs
                    .iter()
                    .map(|input| (input.topic.clone(), input.lease)),
            );
        }
    }
    Ok(read)
}

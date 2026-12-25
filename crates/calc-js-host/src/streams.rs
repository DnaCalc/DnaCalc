//! The running calls of streaming functions (`stream: true`, dc-26wtr.7). A streaming function goes on giving
//! values through `setResult`, so its result is not one answer but a topic whose value changes, as RTD's
//! topics do: a formula reads the topic, and each new value calculates the formulas that read it. Until the
//! first value arrives the formula waits as it waits for a Promise, and shows #BUSY!.
//!
//! Formulas with equal arguments share one call: in Excel a second one shows the current value at once and
//! both go on together. The owner of the calculation moves the values ([`JsStreams::take_news`]) and says
//! which topics are still read ([`JsStreams::release`]), which is when a call ends and `onCanceled` runs.

use crate::{JsHostError, JsInvocation, JsStart, callable::{Engine, StartedCall}};
use calc_func::{
    ADDIN_STREAM_PROVIDER, RtdConnection, RtdConnector, RtdLease, TopicKey, UserFunctionContext, UserFunctionInvocation,
    UserFunctionStep, new_async_request,
};
use calc_value::{CalcValue, CellKey, CoreRef};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    rc::{Rc, Weak},
};

/// The streams of all the add-ins of one program, and the connector that its workbooks read them through.
#[derive(Debug, Default)]
pub struct JsStreams {
    topics: RefCell<BTreeMap<TopicKey, Stream>>,
}

#[derive(Debug)]
struct Stream {
    /// The call's request, which is the topic's lease too.
    call: u64,
    engine: Weak<Engine>,
    /// The number of values so far, and the last one.
    sequence: u64,
    latest: Option<CalcValue>,
    /// The formulas that wait for the first value.
    waiting: BTreeSet<u64>,
    /// Whether a formula has read a value, so that a newer one is news.
    read: bool,
    pushed: bool,
    /// The calculation of every formula that made this call.
    full_calculation: Option<u64>,
}

/// What has arrived since the last time.
#[derive(Debug, Default, PartialEq)]
pub struct StreamNews {
    /// The first value of a stream, for each request that waited for it.
    pub answers: Vec<(u64, CalcValue)>,
    /// The latest value of each other topic that has a new one, with its sequence.
    pub updates: Vec<(TopicKey, RtdLease, u64, CalcValue)>,
}

impl JsStreams {
    /// The formula's reading of `topic`. `start` makes the call, under a new request, when none runs, and for the
    /// first formula of a calculation of every formula: Excel then ends the running call and begins anew. It
    /// gives a value only when it did not get as far as the function, for an argument the function does not take.
    pub(crate) fn read(
        self: &Rc<Self>,
        topic: TopicKey,
        engine: &Weak<Engine>,
        full_calculation: Option<u64>,
        start: impl FnOnce(u64) -> Result<JsStart, JsHostError>,
    ) -> Result<Box<dyn UserFunctionInvocation>, JsHostError> {
        let running = self.topics.borrow().get(&topic).map(|stream| (stream.call, stream.full_calculation));
        if running.is_none_or(|(_, full)| full_calculation.is_some() && full != full_calculation) {
            let call = new_async_request();
            if let JsStart::Value(value) = start(call)? {
                return Ok(Box::new(StartedCall { value: Some(value), waiting: None }));
            }
            let waiting = BTreeSet::new();
            let stream = Stream { call, engine: engine.clone(), sequence: 0, latest: None, waiting, read: false, pushed: false, full_calculation };
            self.topics.borrow_mut().insert(topic.clone(), stream);
            if let (Some((old, _)), Some(engine)) = (running, engine.upgrade())
                && let Ok(mut engine) = engine.try_borrow_mut()
            {
                engine.cancel(old);
            }
        }
        let mut topics = self.topics.borrow_mut();
        let stream = topics.get_mut(&topic).expect("the stream runs");
        let request = stream.latest.is_none().then(new_async_request);
        stream.waiting.extend(request);
        drop(topics);
        Ok(Box::new(StreamCall { streams: Rc::clone(self), topic, request }))
    }

    pub fn is_empty(&self) -> bool {
        self.topics.borrow().is_empty()
    }

    /// Take the values among `settled` that streams gave. The rest answers ordinary calls.
    pub(crate) fn take_values(&self, settled: &mut Vec<(u64, CalcValue)>) {
        let mut topics = self.topics.borrow_mut();
        settled.retain(|(request, value)| {
            let Some(stream) = topics.values_mut().find(|stream| stream.call == *request) else { return true };
            stream.sequence += 1;
            stream.latest = Some(value.clone());
            stream.pushed = true;
            false
        });
    }

    /// Whether [`Self::take_news`] has anything.
    pub fn has_news(&self) -> bool {
        self.topics.borrow().values().any(|stream| stream.pushed)
    }

    /// What the workbook has to be told now. Of several values of one stream only the last counts. While
    /// `answers_only`, new values of topics that a formula has read stay here.
    pub fn take_news(&self, answers_only: bool) -> StreamNews {
        let mut news = StreamNews::default();
        for (topic, stream) in self.topics.borrow_mut().iter_mut().filter(|(_, stream)| stream.pushed) {
            let Some(value) = &stream.latest else { continue };
            news.answers.extend(std::mem::take(&mut stream.waiting).into_iter().map(|request| (request, value.clone())));
            stream.pushed = stream.read && answers_only;
            if stream.read && !answers_only {
                news.updates.push((topic.clone(), RtdLease(stream.call), stream.sequence, value.clone()));
            }
        }
        news
    }

    /// End the streams that no formula waits for and that `reads` says none has read, and those of an add-in
    /// that is gone. Call it while nothing calculates. The workbook then retires the topics returned.
    pub fn release(&self, reads: impl Fn(&TopicKey, RtdLease) -> bool) -> Vec<(TopicKey, RtdLease)> {
        let mut ended = Vec::new();
        self.topics.borrow_mut().retain(|topic, stream| {
            let lease = RtdLease(stream.call);
            let engine = stream.engine.upgrade();
            if engine.is_some() && (!stream.waiting.is_empty() || reads(topic, lease)) {
                return true;
            }
            if let Some(engine) = engine {
                let Ok(mut engine) = engine.try_borrow_mut() else { return true };
                engine.cancel(stream.call);
            }
            ended.push((topic.clone(), lease));
            false
        });
        ended
    }
}

impl RtdConnector for JsStreams {
    /// Only a streaming function's own call reads its topic, never a typed `=RTD()`.
    fn connect(&self, topic: &TopicKey, _: CellKey, declared: bool) -> Result<RtdConnection, String> {
        let mut topics = self.topics.borrow_mut();
        let stream = topics.get_mut(topic).filter(|_| !declared).ok_or("RTD server unavailable")?;
        stream.read = true;
        let provisional = stream.latest.clone().map(|value| (stream.sequence, value));
        Ok(RtdConnection { lease: RtdLease(stream.call), provisional })
    }
}

/// The streams of a program that has another source of live data too, such as native RTD servers.
#[derive(Debug)]
pub struct StreamsBeside {
    pub streams: Rc<JsStreams>,
    pub others: Rc<dyn RtdConnector>,
}

impl StreamsBeside {
    fn of(&self, topic: &TopicKey) -> &dyn RtdConnector {
        if topic.progid == ADDIN_STREAM_PROVIDER { &*self.streams } else { &*self.others }
    }
}

impl RtdConnector for StreamsBeside {
    fn connect(&self, topic: &TopicKey, caller: CellKey, declared: bool) -> Result<RtdConnection, String> {
        self.of(topic).connect(topic, caller, declared)
    }

    fn provisional_pending(&self, topic: &TopicKey, lease: RtdLease, sequence: u64) -> bool {
        self.of(topic).provisional_pending(topic, lease, sequence)
    }
}

/// One formula's reading of a stream.
#[derive(Debug)]
struct StreamCall {
    streams: Rc<JsStreams>,
    topic: TopicKey,
    /// The wait for the first value.
    request: Option<u64>,
}

impl UserFunctionInvocation for StreamCall {
    fn resume(&mut self, context: &mut dyn UserFunctionContext, _quantum: u64) -> Result<UserFunctionStep, String> {
        if let Some(request) = self.request {
            if context.take_async_result(request).is_none() {
                return Ok(UserFunctionStep::Awaiting { request });
            }
            self.request = None;
        }
        let read = context.read_topic(&self.topic, false)?;
        Ok(UserFunctionStep::Complete(read.value.ok_or("the streaming function has no value")?.1))
    }
}

impl Drop for StreamCall {
    /// The stream goes on: the formula may be about to read it again. [`JsStreams::release`] ends it.
    fn drop(&mut self) {
        if let Some(request) = self.request
            && let Some(stream) = self.streams.topics.borrow_mut().get_mut(&self.topic)
        {
            stream.waiting.remove(&request);
        }
    }
}

/// The topic of a call: the same for equal arguments of the same types.
pub(crate) fn topic(engine: &Weak<Engine>, function: &str, invocation: &JsInvocation, arguments: &[CalcValue]) -> TopicKey {
    let mut strings = vec![
        format!("{:p}", engine.as_ptr()),
        function.to_owned(),
        invocation.address.clone().unwrap_or_default(),
        format!("{:?}", invocation.parameter_addresses),
    ];
    strings.extend(arguments.iter().map(|argument| {
        let mut text = String::new();
        spell(argument, &mut text);
        text
    }));
    TopicKey::new(ADDIN_STREAM_PROVIDER, "", &strings)
}

fn spell(value: &CalcValue, out: &mut String) {
    let written = match value.core_ref() {
        CoreRef::Number(number) => write!(out, "n{:x};", number.to_bits()),
        CoreRef::Logical(value) => write!(out, "l{value};"),
        CoreRef::Text(text) => write!(out, "t{:?};", text.utf16_code_units()),
        CoreRef::Error(code) => write!(out, "{};", code.excel_spelling()),
        CoreRef::Array(array) => {
            for cell in array.iter_row_major() {
                spell(cell, out);
            }
            write!(out, "{}x{};", array.shape().rows, array.shape().cols)
        }
        CoreRef::Empty | CoreRef::Missing | CoreRef::Reference(_) => write!(out, "-;"),
    };
    written.expect("writing text");
}

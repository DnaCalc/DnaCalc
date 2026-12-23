//! An add-in that is not Office.js, in the same kind of Worker: the host sends a script that makes the guest,
//! `(bytes, ask, settle) => ({ request })` or a promise of it, and from then on bytes go both ways.
//!
//! A guest can ask the host something while it works on a request, and the host can send it another request
//! before it answers: an Excel add-in reads cells and calls its own functions that way. Neither thread runs
//! while the other does. What a guest finishes later, on its own, it hands to `settle` with a number the host
//! gave it, and the host finds it in [`BrowserGuest::take_settled`].

use crate::JsHostError;
use crate::browser_engine::{HEADER, Live, js_text, open, registration, set, settled};
use js_sys::{Atomics, Date, Object, Uint8Array};
use std::cell::{Cell, RefCell};
use std::time::Duration;

/// Requests inside requests, as the calling thread's stack allows.
const MAX_DEPTH: u32 = 32;

/// What the host says in the shared buffer (`browser_worker.js`).
const ANSWER: u8 = 0;
const REQUEST: u8 = 1;
const FAILURE: u8 = 2;

pub struct BrowserGuest {
    live: Live,
    time: Duration,
    /// How many requests are being worked on, each asked for while the one before it waits.
    depth: Cell<u32>,
    /// Why the Worker was ended.
    stopped: RefCell<Option<String>>,
}

impl BrowserGuest {
    /// Make the guest in a started Worker (await [`crate::BrowserWorker::warm`] with 1 first). `start` bounds
    /// this and `time` each request; the time the host takes for its own answers does not count.
    pub fn load(script: &str, content: &[u8], start: Duration, time: Duration) -> Result<Self, JsHostError> {
        let mut live = Live::take().ok_or_else(|| {
            JsHostError::Execution("no started browser Worker: await BrowserWorker::warm before loading a guest".into())
        })?;
        live.listen();
        let message = Object::new();
        set(&message, "op", "guest");
        set(&message, "source", script);
        set(&message, "bytes", Uint8Array::from(content));
        let before = live.replies()?;
        live.worker.post_message(&message).map_err(|e| registration(js_text(e)))?;
        let guest = Self { live, time, depth: Cell::new(0), stopped: RefCell::new(None) };
        guest.converse(before, start, &mut |_| Vec::new())?;
        Ok(guest)
    }

    /// What the guest has settled since the last time, by the host's numbers; [`BrowserWorker::on_settled`]
    /// says when to ask.
    ///
    /// [`BrowserWorker::on_settled`]: crate::BrowserWorker::on_settled
    pub fn take_settled(&self) -> Vec<(u64, Result<Vec<u8>, JsHostError>)> {
        let inbox = self.live.inbox().into_iter();
        inbox.map(|(request, bytes)| (request, open(&bytes, 0).map(<[u8]>::to_vec))).collect()
    }

    /// Why the guest has ended, if it has: it settles nothing any more.
    pub fn stopped(&self) -> Option<String> {
        self.stopped.borrow().clone()
    }

    /// Send a request and wait for its reply, answering what the guest asks meanwhile with `serve`. A guest
    /// that runs longer than its time is ended for good.
    pub fn request(&self, request: &[u8], serve: &mut dyn FnMut(&[u8]) -> Vec<u8>) -> Result<Vec<u8>, JsHostError> {
        if let Some(why) = &*self.stopped.borrow() {
            return Err(JsHostError::Execution(why.clone()));
        }
        if self.depth.get() >= MAX_DEPTH {
            return Err(JsHostError::Execution("the add-in's functions call each other too deeply".into()));
        }
        let before = self.live.replies()?;
        if self.depth.get() == 0 {
            let message = Object::new();
            set(&message, "op", "request");
            set(&message, "bytes", Uint8Array::from(request));
            self.live.worker.post_message(&message).map_err(|e| registration(js_text(e)))?;
        } else {
            self.say(REQUEST, request)?;
        }
        self.converse(before, self.time, serve)
    }

    fn converse(
        &self,
        mut before: i32,
        time: Duration,
        serve: &mut dyn FnMut(&[u8]) -> Vec<u8>,
    ) -> Result<Vec<u8>, JsHostError> {
        const ASKS: u8 = 5;
        let mut end = Date::now() + time.as_secs_f64() * 1000.0;
        loop {
            let reply = match self.live.reply_after(before, end) {
                Err(JsHostError::Timeout) => {
                    self.live.worker.terminate();
                    let why = format!(
                        "the add-in was stopped because it ran longer than {} seconds; load it again to use it",
                        time.as_secs()
                    );
                    *self.stopped.borrow_mut() = Some(why.clone());
                    settled();
                    return Err(JsHostError::Execution(why));
                }
                reply => reply?,
            };
            let Some((&ASKS, question)) = reply.split_first() else {
                return open(&reply, 0).map(<[u8]>::to_vec);
            };
            let asked = Date::now();
            self.depth.set(self.depth.get() + 1);
            let answer = serve(question);
            self.depth.set(self.depth.get() - 1);
            if let Some(why) = &*self.stopped.borrow() {
                return Err(JsHostError::Execution(why.clone()));
            }
            // Requests made while serving have had replies of their own.
            before = self.live.replies()?;
            match self.say(ANSWER, &answer) {
                Err(JsHostError::Execution(why)) => self.say(FAILURE, why.as_bytes())?,
                said => said?,
            }
            end += Date::now() - asked;
        }
    }

    /// Put something in the shared buffer and wake the guest, which waits for it.
    fn say(&self, kind: u8, content: &[u8]) -> Result<(), JsHostError> {
        let start = HEADER + 1;
        if content.len() > (self.live.bytes.length() - start) as usize {
            return Err(JsHostError::Execution("the values are too large for the browser bridge buffer".into()));
        }
        let fault = |e| registration(js_text(e));
        self.live.bytes.set_index(HEADER, kind);
        self.live.bytes.subarray(start, start + content.len() as u32).copy_from(content);
        Atomics::store(&self.live.flags, 3, content.len() as i32).map_err(fault)?;
        Atomics::add(&self.live.flags, 2, 1).map_err(fault)?;
        Atomics::notify(&self.live.flags, 2).map_err(fault)?;
        Ok(())
    }
}

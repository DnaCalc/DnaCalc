#[cfg(target_arch = "wasm32")]
mod worker {
    use calc_host::dialog_page::{DialogPage, Heard};
    use calc_js_host::{BrowserGuest, BrowserWorker, ExecLimits, JsHostError};
    use calc_skin::{Envelope, Message, Origin, Packet, Refusal, ViewId, WritePolicy, decode};
    use calc_skin_host::{Connection, Pace, SkinHost};
    use calc_xll_page::{AddinLink, Serve};
    use dna_calc_preview_worker::Hosted;
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        time::Duration,
    };
    use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
    use web_sys::{DedicatedWorkerGlobalScope, MessageEvent, MessagePort};

    fn post(scope: &DedicatedWorkerGlobalScope, packet: Packet) -> Result<(), JsValue> {
        let text = serde_json::to_string(&packet.envelope).map_err(|error| error.to_string())?;
        let Some(bytes) = packet.bytes else { return scope.post_message(&text.into()) };
        let bytes = js_sys::Uint8Array::from(bytes.as_slice()).buffer();
        let message = js_sys::Array::of2(&text.into(), &bytes);
        scope.post_message_with_transfer(&message, &js_sys::Array::of1(&bytes))
    }

    fn frames(scope: &DedicatedWorkerGlobalScope, port: &Connection) -> Result<(), JsValue> {
        for packet in port.next_packets().map_err(|error| format!("{error:?}"))? {
            post(scope, packet)?;
        }
        Ok(())
    }

    thread_local! {
        /// Whether the program waits for a file ([`fetch`]). Safari lets timers and messages come meanwhile, in the middle
        /// of what asked for it.
        static FETCHES: Cell<bool> = const { Cell::new(false) };
        /// What came meanwhile, in its order. The clock comes soon after and takes it along.
        static LATER: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
    }

    /// Run what may start or go on with a macro: one on the JIT can wait for the page only inside this.
    fn enter(body: impl FnOnce() + 'static) {
        if FETCHES.get() {
            LATER.with_borrow_mut(|later| later.push(Box::new(body)));
            return;
        }
        let earlier = LATER.take();
        let body = move || {
            for one in earlier {
                one();
            }
            body();
        };
        thread_local! {
            /// What is thrown inside only rejects the promise. The page listens for errors of this Worker.
            static REPORT: Closure<dyn FnMut(JsValue)> = Closure::new(|error: JsValue| {
                let report = js_sys::Reflect::get(&js_sys::global(), &"reportError".into());
                if let Ok(report) = report.and_then(JsCast::dyn_into::<js_sys::Function>) {
                    let _ = report.call1(&JsValue::NULL, &error);
                }
            });
        }
        let ended = calc_vba::enter_from_page(body);
        REPORT.with(|report| drop(ended.catch(report)));
    }

    /// The least and the longest (ms) that the Worker calculates before it answers the page again.
    const SLICE: (f64, f64) = (12., 150.);

    /// How the calculation goes on: at which pace, for how long at a time, and whether its next slice waits its turn
    /// already, so that a message meanwhile starts no second row of them.
    #[derive(Clone, Copy)]
    struct Going {
        pace: Pace,
        length: f64,
        waits: bool,
    }

    thread_local!(static GOING: Cell<Going> = Cell::new(Going { pace: Pace::default(), length: SLICE.0, waits: false }));

    /// Calculates for a slice, sends the page what changed, and goes on after the messages that came meanwhile.
    fn advance(scope: DedicatedWorkerGlobalScope, host: Rc<SkinHost>, port: Rc<Connection>) {
        let going = GOING.get();
        if going.waits {
            return;
        }
        GOING.set(Going { waits: true, ..going });
        let task = Closure::once_into_js({
            let scope = scope.clone();
            move || {
                GOING.set(Going { waits: false, ..GOING.get() });
                enter(move || {
                    let clock = || scope.performance().map_or(0., |clock| clock.now());
                    let Going { mut pace, length, .. } = GOING.get();
                    let start = clock();
                    let mut at = start;
                    let more = loop {
                        let more = host.advance_at_most(pace.formulas());
                        let now = clock();
                        pace = pace.after(Duration::from_secs_f64((now - at).max(0.) / 1000.));
                        at = now;
                        if !more || now - start >= length {
                            break more;
                        }
                    };
                    if let Err(error) = frames(&scope, &port) {
                        wasm_bindgen::throw_val(error);
                    }
                    // In a large workbook an update takes far longer to prepare than this slice; the next is as long.
                    let length = (clock() - at).clamp(SLICE.0, SLICE.1);
                    GOING.set(Going { pace, length, ..GOING.get() });
                    if more {
                        advance(scope, host, port);
                    }
                })
            }
        });
        if let Err(error) =
            scope.set_timeout_with_callback_and_timeout_and_arguments_0(task.unchecked_ref(), 0)
        {
            GOING.set(going);
            wasm_bindgen::throw_val(error);
        }
    }

    /// Calculate on with what asynchronous add-in functions answer, as soon as this Worker is idle.
    fn deliver_addin_results(scope: DedicatedWorkerGlobalScope, hosted: Rc<Hosted>, port: Rc<Connection>) {
        let deliver = Closure::<dyn FnMut()>::new({
            let scope = scope.clone();
            move || {
                let (scope, hosted, port) = (scope.clone(), hosted.clone(), port.clone());
                enter(move || {
                    if hosted.deliver_addin_results() {
                        advance(scope, hosted.host.clone(), port);
                    }
                })
            }
        });
        BrowserWorker::on_settled(move || {
            let _ = scope.set_timeout_with_callback_and_timeout_and_arguments_0(deliver.as_ref().unchecked_ref(), 0);
        });
    }

    /// The browser's local date and time as a 1900-system serial.
    fn local_serial() -> f64 {
        let now = js_sys::Date::new_0();
        (now.get_time() - now.get_timezone_offset() * 60_000.0) / 86_400_000.0 + 25_569.0
    }

    fn global(name: &str) -> JsValue {
        js_sys::Reflect::get(&js_sys::global(), &name.into()).unwrap_or(JsValue::UNDEFINED)
    }

    /// Whether a browser lets this Worker stop and wait. WebKit on Linux calls the page isolated and still gives a
    /// Worker no memory to share.
    fn isolated() -> bool {
        global("crossOriginIsolated").as_bool() == Some(true) && !global("SharedArrayBuffer").is_undefined()
    }

    /// Take add-ins that run code where the page can: each runs in a Worker of its own and a calculation waits
    /// for it, which a browser allows only to a cross-origin-isolated page.
    fn offer_worker_addins(hosted: &Hosted) {
        if !isolated() {
            hosted.refuse_worker_addins("they need security headers that this website does not send");
            return;
        }
        if let Some(script) = global("__dnaAddinWorker").as_string() {
            BrowserWorker::serve_from(script);
        }
        hosted.run_worker_addins(|| Box::new(BrowserWorker::new(ExecLimits::default())), start_xll);
    }

    /// Opening an add-in compiles it; a call of one of its functions holds the workbook until it answers.
    const XLL_START: Duration = Duration::from_secs(20);
    const XLL_CALL: Duration = Duration::from_secs(20);

    struct WorkerLink(BrowserGuest);

    impl AddinLink for WorkerLink {
        fn request(&self, request: &[u8], serve: Serve<'_>) -> Result<Vec<u8>, String> {
            self.0.request(request, serve).map_err(told)
        }
        fn take_settled(&self) -> Vec<(u64, Result<Vec<u8>, String>)> {
            self.0.take_settled().into_iter().map(|(request, reply)| (request, reply.map_err(told))).collect()
        }
        fn ended(&self) -> bool {
            self.0.stopped().is_some()
        }
    }

    fn start_xll(content: &[u8]) -> Result<Rc<dyn AddinLink>, String> {
        Ok(Rc::new(WorkerLink(BrowserGuest::load(calc_xll_page::GUEST, content, XLL_START, XLL_CALL).map_err(told)?)))
    }

    /// The fault alone: this add-in is no custom function script.
    fn told(why: JsHostError) -> String {
        match why {
            JsHostError::Registration(why) | JsHostError::Execution(why) => why,
            why => why.to_string(),
        }
    }

    /// The Workers an add-in takes. A browser starts them only while this one is idle.
    #[derive(Clone, Copy, PartialEq)]
    enum Workers {
        None,
        Starting,
        /// Started, or they could not be, which loading the add-in reports.
        Settled,
    }

    /// Whether what the page asked of its add-ins can be carried out now.
    fn addins_ready(hosted: &Hosted, workers: &Rc<Cell<Workers>>) -> bool {
        if !hosted.addin_worker_waits() {
            return true;
        }
        match workers.get() {
            Workers::None => {
                workers.set(Workers::Starting);
                let workers = workers.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let _ = BrowserWorker::warm(2).await;
                    workers.set(Workers::Settled);
                });
                false
            }
            Workers::Starting => false,
            Workers::Settled => {
                workers.set(Workers::None);
                true
            }
        }
    }

    fn clock(
        scope: &DedicatedWorkerGlobalScope,
        hosted: Rc<Hosted>,
        port: Rc<Connection>,
    ) -> Result<(), JsValue> {
        let Some(time) = scope.performance() else {
            return Ok(());
        };
        hosted.host.enable_model_clock();
        hosted.set_local_clock(local_serial);
        hosted.host.set_wall_clock(|| Some(local_serial()));
        let mut last = time.now();
        let workers = Rc::new(Cell::new(Workers::None));
        let drive = Closure::<dyn FnMut()>::new({
            let scope = scope.clone();
            move || {
                if FETCHES.get() {
                    return;
                }
                let now = time.now();
                let elapsed = Duration::from_secs_f64((now - last).max(0.0) / 1000.0);
                last = now;
                let (scope, hosted, port, workers) = (scope.clone(), hosted.clone(), port.clone(), workers.clone());
                enter(move || {
                    let ran = (addins_ready(&hosted, &workers) && hosted.serve_addins())
                        | hosted.run_due_macro()
                        | hosted.take_waiting_form_input();
                    let streamed = hosted.tend_streams();
                    if hosted.host.advance_model_clock(elapsed) || ran || streamed {
                        advance(scope, hosted.host.clone(), port);
                    }
                })
            }
        });
        scope.set_interval_with_callback_and_timeout_and_arguments_0(
            drive.as_ref().unchecked_ref(),
            50,
        )?;
        drive.forget();
        Ok(())
    }

    /// The page while this Worker is stopped, because an add-in's command waits for its dialog box. What this Worker
    /// says still goes out on the channel, and what the page says comes through memory that both have. The page writes
    /// it there piece by piece (web/form-carrier.js).
    struct StoppedPage {
        channel: MessagePort,
        /// 0: free, 1: a piece and more to come, 2: the last piece. Then its length.
        flags: js_sys::Int32Array,
        bytes: js_sys::Uint8Array,
    }

    impl StoppedPage {
        /// `memory` is what the page gave this Worker for it.
        fn new(channel: MessagePort, memory: &js_sys::SharedArrayBuffer) -> Self {
            let flags = js_sys::Int32Array::new_with_byte_offset_and_length(memory, 0, 2);
            Self { channel, flags, bytes: js_sys::Uint8Array::new_with_byte_offset(memory, 8) }
        }

        /// The next piece, and whether it is the last of its message.
        fn piece(&self, most: Duration) -> Result<Option<(Vec<u8>, bool)>, JsValue> {
            js_sys::Atomics::wait_with_timeout(&self.flags, 0, 0, most.as_secs_f64() * 1000.)?;
            let state = js_sys::Atomics::load(&self.flags, 0)?;
            if state == 0 {
                return Ok(None);
            }
            let length = js_sys::Atomics::load(&self.flags, 1)? as u32;
            let piece = self.bytes.slice(0, length).to_vec();
            js_sys::Atomics::store(&self.flags, 0, 0)?;
            Ok(Some((piece, state == 2)))
        }
    }

    impl DialogPage for StoppedPage {
        fn send(&self, message: String) -> bool {
            self.channel.post_message(&message.into()).is_ok()
        }

        fn begin(&self) {
            let _ = js_sys::Atomics::store(&self.flags, 0, 0);
        }

        fn next(&self, most: Duration) -> Heard {
            let mut said = Vec::new();
            loop {
                match self.piece(most) {
                    Ok(Some((piece, last))) => {
                        said.extend(piece);
                        if last {
                            return Heard::Said(String::from_utf8_lossy(&said).into_owned());
                        }
                    }
                    Ok(None) if said.is_empty() => return Heard::Nothing,
                    Ok(None) => {}
                    Err(_) => return Heard::Gone,
                }
            }
        }
    }

    /// Show UserForms in the page, on the channel it gave this Worker (web/form-carrier.js).
    fn show_forms(scope: DedicatedWorkerGlobalScope, hosted: Rc<Hosted>, port: Rc<Connection>) {
        let Ok(channel) = js_sys::Reflect::get(&scope, &"__dnaForms".into()).and_then(JsCast::dyn_into::<MessagePort>) else {
            return;
        };
        // Only such a page runs add-ins that have dialog boxes (`offer_worker_addins`).
        if isolated() {
            match js_sys::Reflect::get(&scope, &"__dnaDialog".into()).and_then(JsCast::dyn_into::<js_sys::SharedArrayBuffer>) {
                Ok(memory) => hosted.show_addin_dialogs(Rc::new(StoppedPage::new(channel.clone(), &memory))),
                Err(reason) => web_sys::console::error_1(&reason),
            }
        }
        hosted.show_forms({
            let channel = channel.clone();
            move |message| {
                let _ = channel.post_message(&message.into());
            }
        });
        let receive = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            let Some(message) = event.data().as_string() else { return };
            let (scope, hosted, port) = (scope.clone(), hosted.clone(), port.clone());
            enter(move || match hosted.take_form_message(message) {
                Ok(true) => advance(scope, hosted.host.clone(), port),
                Ok(false) => {}
                Err(reason) => web_sys::console::error_1(&reason.into()),
            });
        });
        // Setting the handler also lets the channel's messages in.
        channel.set_onmessage(Some(receive.as_ref().unchecked_ref()));
        receive.forget();
    }

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(catch, js_name = __dnaOwnFile)]
        fn own_file(name: &str) -> Result<js_sys::Uint8Array, JsValue>;
    }

    /// The bytes of a file that is published beside the worker's script.
    fn fetch(name: &str) -> Result<Vec<u8>, String> {
        FETCHES.set(true);
        let file = own_file(name);
        FETCHES.set(false);
        file.map(|bytes| bytes.to_vec()).map_err(|error| {
            error.dyn_ref::<js_sys::Error>().map_or_else(
                || format!("request for {name} failed: {error:?}"),
                |error| String::from(error.message()),
            )
        })
    }

    /// Read on demand by the browser harness after the form has answered.
    #[wasm_bindgen]
    pub fn forms_code_usage() -> String {
        let made: Vec<_> = calc_vba::calcforms::jit_made().collect();
        serde_json::to_string(&made).unwrap()
    }

    #[wasm_bindgen(start)]
    pub fn start() -> Result<(), JsValue> {
        let scope: DedicatedWorkerGlobalScope = js_sys::global().dyn_into()?;
        web_time::set_clock(|| js_sys::Date::now() / 1000.);
        calc_vba::set_forms_code_source(
            || fetch("forms.code"),
            |line| web_sys::console::warn_1(&line.into()),
        );
        calc_chart_render::set_font_source(fetch);
        let hosted = Rc::new(dna_calc_preview_worker::build(scope.navigator().language().as_deref())?);
        offer_worker_addins(&hosted);
        let host = hosted.host.clone();
        let port = Rc::new(host.connect(
            Origin::User {
                view: ViewId("classic".into()),
            },
            WritePolicy::Commit,
        ));
        deliver_addin_results(scope.clone(), hosted.clone(), port.clone());
        show_forms(scope.clone(), hosted.clone(), port.clone());
        clock(&scope, hosted.clone(), port.clone())?;
        let receive = Closure::<dyn FnMut(MessageEvent)>::new({
            let scope = scope.clone();
            move |event: MessageEvent| {
                let (scope, host, port, hosted) = (scope.clone(), host.clone(), port.clone(), hosted.clone());
                enter(move || {
                    if let Err(error) = receive_packet(&scope, &host, &port, &event) {
                        wasm_bindgen::throw_val(error);
                    }
                    // What the person does in an add-in's pane shouldn't wait for the clock.
                    if !hosted.addin_worker_waits() && hosted.serve_addins() {
                        advance(scope, host, port);
                    }
                });
            }
        });
        scope.set_onmessage(Some(receive.as_ref().unchecked_ref()));
        receive.forget();
        Ok(())
    }

    /// Carry out one message of the page.
    fn receive_packet(
        scope: &DedicatedWorkerGlobalScope,
        host: &Rc<SkinHost>,
        port: &Rc<Connection>,
        event: &MessageEvent,
    ) -> Result<(), JsValue> {
        let data = event.data();
        let (control, bytes) = if js_sys::Array::is_array(&data) {
            let packet = js_sys::Array::from(&data);
            (
                packet.get(0).as_string(),
                Some(js_sys::Uint8Array::new(&packet.get(1)).to_vec()),
            )
        } else {
            (data.as_string(), None)
        };
        let packet = control
            .ok_or_else(|| Refusal::Transport("Expected a control message".into()))
            .and_then(|text| decode(text.as_bytes(), bytes));
        // A macro waiting at a prompt has its reply in a later batch of `frames`.
        let reply = match packet {
            Ok(packet) => port.handle_later(packet),
            Err(reason) => Some(Packet { envelope: Envelope::new(0, Message::Failure(reason)), bytes: None }),
        };
        if let Some(reply) = reply {
            post(scope, reply)?;
        }
        frames(scope, port)?;
        if host.has_pending_calculation() {
            advance(scope.clone(), host.clone(), port.clone());
        }
        Ok(())
    }
}

fn main() {}

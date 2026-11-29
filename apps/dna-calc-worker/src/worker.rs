//! Dedicated workbook worker entry, loaded from its separate wasm module by worker.js.
//! JSON controls, binary tile fragments and transferred package bytes travel independently.
//!
//! Follows DnaTreeCalc bf6dfd7 `src/dnatreecalc-web/src/worker_runtime.rs`.

#[cfg(target_arch = "wasm32")]
use crate::{message, wire::Event};

/// Whether this wasm instance runs in a dedicated worker rather than a page.
pub fn in_worker() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        js_sys::global()
            .dyn_into::<web_sys::DedicatedWorkerGlobalScope>()
            .is_ok()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

#[cfg(target_arch = "wasm32")]
fn scope() -> web_sys::DedicatedWorkerGlobalScope {
    use wasm_bindgen::JsCast;
    js_sys::global().unchecked_into()
}

#[cfg(target_arch = "wasm32")]
fn post(text: &str) {
    let _ = scope().post_message(&wasm_bindgen::JsValue::from_str(text));
}

#[cfg(target_arch = "wasm32")]
fn transfer(text: &str, bytes: &[u8]) -> Result<(), wasm_bindgen::JsValue> {
    let array = js_sys::Uint8Array::from(bytes);
    let buffer = array.buffer();
    let pair = js_sys::Array::of2(&text.into(), &buffer);
    scope().post_message_with_transfer(&pair, &js_sys::Array::of1(&buffer))
}

#[cfg(target_arch = "wasm32")]
fn post_event(event: Event) -> bool {
    match message::event(event) {
        Ok((text, None)) => post(&text),
        Ok((text, Some(bytes))) => {
            if transfer(&text, &bytes).is_err() {
                post(&message::failure(
                    None,
                    "Could not transfer tile fragment".into(),
                ));
                return false;
            }
        }
        Err(reason) => {
            post(&message::failure(None, reason));
            return false;
        }
    }
    true
}

#[cfg(target_arch = "wasm32")]
fn make_worker_server() -> crate::server::Server {
    let mut server = crate::server::Server::new();
    server.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
    server.set_fetch_route(std::rc::Rc::new(BrowserFetch::default()));
    server
}

/// Starts the worker: installs the message handler, opens the OPFS private C: drive
/// synchronous access handle, then tells the page it is listening.
pub fn start() {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        use wasm_bindgen::prelude::Closure;
        std::panic::set_hook(Box::new(|info| {
            post(&message::failure(
                None,
                format!("the worker panicked: {info}"),
            ));
        }));
        let on_message = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(handle);
        scope().set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        on_message.forget();
        wasm_bindgen_futures::spawn_local(async {
            let fs = crate::browser_fs::open_browser_fs_from_worker_url().await;
            SERVER.with(|server| {
                let mut server = server.borrow_mut();
                let srv = server.get_or_insert_with(make_worker_server);
                srv.set_browser_fs(fs);
            });
            let queued = EARLY_MESSAGES.with(|q| std::mem::take(&mut *q.borrow_mut()));
            READY.with(|r| r.set(true));
            post(&message::started());
            for event in queued {
                dispatch(event);
            }
        });
    }
}

#[cfg(target_arch = "wasm32")]
fn handle(event: web_sys::MessageEvent) {
    if !READY.with(|r| r.get()) {
        EARLY_MESSAGES.with(|q| q.borrow_mut().push(event));
        return;
    }
    dispatch(event);
}

#[cfg(target_arch = "wasm32")]
fn dispatch(event: web_sys::MessageEvent) {
    let Some((text, bytes)) = dna_calc_protocol::unpack(event.data()) else {
        post(&message::failure(
            None,
            "a message that is not text".to_owned(),
        ));
        return;
    };
    let (reply, out, events) = SERVER.with(|server| {
        let mut server = server.borrow_mut();
        let server = server.get_or_insert_with(make_worker_server);
        let (reply, out) = crate::server::answer_text(server, &text, bytes);
        (reply, out, server.take_events())
    });
    // Post events available to send before the reply, as the in-process transport does.
    // A subscription with an outstanding flight may publish the change after its TileAck.
    for event in events {
        if !post_event(event) {
            return;
        }
    }
    match out {
        None => post(&reply),
        Some(bytes) => {
            // A saved package travels beside the reply, its buffer transferred.
            let _ = transfer(&reply, &bytes);
        }
    }
    schedule_calculation();
}

/// A timer queues a worker task. A chain of resolved promises would keep input behind the
/// calculation's microtasks and would not provide this handoff.
#[cfg(target_arch = "wasm32")]
fn schedule_calculation() {
    use wasm_bindgen::{JsCast, prelude::Closure};
    let pending = SERVER.with(|server| {
        server
            .borrow()
            .as_ref()
            .is_some_and(|server| server.has_pending_calculation())
    });
    if !pending || DRIVE_PENDING.with(|scheduled| scheduled.replace(true)) {
        return;
    }
    let callback = Closure::once_into_js(|| {
        DRIVE_PENDING.with(|scheduled| scheduled.set(false));
        let events = SERVER.with(|server| {
            let mut server = server.borrow_mut();
            let Some(server) = server.as_mut() else {
                return Vec::new();
            };
            server.advance_calculation();
            server.take_events()
        });
        for event in events {
            if !post_event(event) {
                return;
            }
        }
        schedule_calculation();
    });
    if scope()
        .set_timeout_with_callback_and_timeout_and_arguments_0(callback.unchecked_ref(), 0)
        .is_err()
    {
        DRIVE_PENDING.with(|scheduled| scheduled.set(false));
        post(&message::failure(
            None,
            "could not schedule the calculation continuation".into(),
        ));
    }
}

/// WEBSERVICE and IMAGE through the worker's `fetch`. A cross-origin URL answers only when its
/// server allows it (CORS); anything the browser refuses is a failed fetch.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Default)]
struct BrowserFetch {
    next: std::cell::Cell<u64>,
}

#[cfg(target_arch = "wasm32")]
impl calc_func::FetchRoute for BrowserFetch {
    fn begin(&self, request: calc_func::FetchRequest) -> u64 {
        let id = self.next.get() + 1;
        self.next.set(id);
        wasm_bindgen_futures::spawn_local(async move {
            let reply = fetch_url(&request.url).await;
            let value = reply.into_value(request.kind);
            let events = SERVER.with(|server| {
                let mut server = server.borrow_mut();
                let Some(server) = server.as_mut() else {
                    return Vec::new();
                };
                server.complete_fetch(id, value);
                server.take_events()
            });
            for event in events {
                if !post_event(event) {
                    return;
                }
            }
            schedule_calculation();
        });
        id
    }
}

#[cfg(target_arch = "wasm32")]
async fn fetch_url(url: &str) -> calc_func::FetchReply {
    use calc_func::FetchReply;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let Ok(response) = JsFuture::from(scope().fetch_with_str(url)).await else {
        return FetchReply::Failed;
    };
    let Ok(response) = response.dyn_into::<web_sys::Response>() else {
        return FetchReply::Failed;
    };
    if response.status() >= 400 {
        return FetchReply::Status(response.status());
    }
    let Ok(promise) = response.array_buffer() else {
        return FetchReply::Failed;
    };
    match JsFuture::from(promise).await {
        Ok(buffer) => FetchReply::Body(js_sys::Uint8Array::new(&buffer).to_vec()),
        Err(_) => FetchReply::Failed,
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static SERVER: std::cell::RefCell<Option<crate::server::Server>> = const { std::cell::RefCell::new(None) };
    static DRIVE_PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static EARLY_MESSAGES: std::cell::RefCell<Vec<web_sys::MessageEvent>> = const { std::cell::RefCell::new(Vec::new()) };
}

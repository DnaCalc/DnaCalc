#[cfg(target_arch = "wasm32")]
mod worker {
    use calc_skin::{Envelope, Message, Origin, Packet, Refusal, ViewId, WritePolicy, decode};
    use calc_skin_host::{Connection, SkinHost};
    use dna_calc_preview_worker::Hosted;
    use std::{rc::Rc, time::Duration};
    use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
    use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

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

    fn advance(scope: DedicatedWorkerGlobalScope, host: Rc<SkinHost>, port: Rc<Connection>) {
        let task = Closure::once_into_js({
            let scope = scope.clone();
            move || {
                let more = host.advance();
                if let Err(error) = frames(&scope, &port) {
                    wasm_bindgen::throw_val(error);
                }
                if more {
                    advance(scope, host, port);
                }
            }
        });
        if let Err(error) =
            scope.set_timeout_with_callback_and_timeout_and_arguments_0(task.unchecked_ref(), 0)
        {
            wasm_bindgen::throw_val(error);
        }
    }

    /// The browser's local date and time as a 1900-system serial.
    fn local_serial() -> f64 {
        let now = js_sys::Date::new_0();
        (now.get_time() - now.get_timezone_offset() * 60_000.0) / 86_400_000.0 + 25_569.0
    }

    fn clock(
        scope: &DedicatedWorkerGlobalScope,
        hosted: Hosted,
        port: Rc<Connection>,
    ) -> Result<(), JsValue> {
        let Some(time) = scope.performance() else {
            return Ok(());
        };
        hosted.host.enable_model_clock();
        hosted.set_local_clock(local_serial);
        hosted.host.set_wall_clock(|| Some(local_serial()));
        let mut last = time.now();
        let drive = Closure::<dyn FnMut()>::new({
            let scope = scope.clone();
            move || {
                let now = time.now();
                let elapsed = Duration::from_secs_f64((now - last).max(0.0) / 1000.0);
                last = now;
                let ran = hosted.serve_addins() | hosted.run_due_macro();
                if hosted.host.advance_model_clock(elapsed) || ran {
                    advance(scope.clone(), hosted.host.clone(), port.clone());
                }
            }
        });
        scope.set_interval_with_callback_and_timeout_and_arguments_0(
            drive.as_ref().unchecked_ref(),
            50,
        )?;
        drive.forget();
        Ok(())
    }

    #[wasm_bindgen(start)]
    pub fn start() -> Result<(), JsValue> {
        let scope: DedicatedWorkerGlobalScope = js_sys::global().dyn_into()?;
        let hosted = dna_calc_preview_worker::build(scope.navigator().language().as_deref())?;
        let host = hosted.host.clone();
        let port = Rc::new(host.connect(
            Origin::User {
                view: ViewId("classic".into()),
            },
            WritePolicy::Commit,
        ));
        clock(&scope, hosted, port.clone())?;
        let receive = Closure::<dyn FnMut(MessageEvent)>::new({
            let scope = scope.clone();
            move |event: MessageEvent| {
                let result = (|| {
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
                        post(&scope, reply)?;
                    }
                    frames(&scope, &port)?;
                    if host.has_pending_calculation() {
                        advance(scope.clone(), host.clone(), port.clone());
                    }
                    Ok::<(), JsValue>(())
                })();
                if let Err(error) = result {
                    wasm_bindgen::throw_val(error);
                }
            }
        });
        scope.set_onmessage(Some(receive.as_ref().unchecked_ref()));
        receive.forget();
        Ok(())
    }
}

fn main() {}

//! The dialog box of a C API add-in (`DIALOG.BOX`) and its message box (`ALERT`), while its command waits for the person.
//! The program sends the form and hears each thing the person does in it (`calc_host::dialog_page` has the messages), as
//! the add-in's modal panes do. The messages go the way of VBA's forms (`__dnacalcFormCarrier`), which every program
//! that shows this page has.

use crate::form_panes::dialog;
use dna_forms::{Form, wire};
use leptos::prelude::*;
use web_sys::js_sys;
use leptos::wasm_bindgen::{JsCast, JsValue, closure::Closure};
use serde_json::{Value, json};

const MARK: &str = "dialog:";

fn carrier(call: &str, with: &JsValue) {
    let carrier = js_sys::Reflect::get(&window(), &JsValue::from_str("__dnacalcFormCarrier")).ok().filter(JsValue::is_object);
    let Some(carrier) = carrier else { return };
    let call = js_sys::Reflect::get(&carrier, &JsValue::from_str(call)).ok().and_then(|call| call.dyn_into::<js_sys::Function>().ok());
    if let Some(call) = call {
        let _ = call.call1(&carrier, with);
    }
}

/// Send the program something about the dialog box.
fn send(said: &Value) {
    carrier("send", &JsValue::from_str(&format!("{MARK}{said}")));
}

pub fn mount(session: crate::Session) -> impl IntoView {
    let (form, failed, first) = (RwSignal::new(None::<Form>), RwSignal::new(None::<String>), RwSignal::new(None::<String>));
    let message = RwSignal::new(None::<(String, i32)>);
    let open = Memo::new(move |_| form.with(Option::is_some));
    let ready = crate::pane_form::ready();
    let sent = StoredValue::new(0u64);
    let tell = move |event: Value| {
        sent.update_value(|sent| *sent += 1);
        send(&json!({ "number": sent.get_value(), "event": event }));
    };
    let hear = move |text: JsValue| {
        let text = text.as_string();
        let Some(told) = text.as_deref().and_then(|text| text.strip_prefix(MARK)) else { return };
        let told: Value = serde_json::from_str(told).unwrap_or_default();
        if let Some(text) = told["ask"]["text"].as_str() {
            message.set(Some((text.to_owned(), told["ask"]["buttons"].as_i64().unwrap_or_default() as i32)));
            return send(&json!({ "shown": true }));
        }
        if told["form"].is_null() {
            message.set(None);
            return form.set(None);
        }
        if told["new"] == true {
            sent.set_value(0);
        } else if told["seen"].as_u64() < Some(sent.get_value()) {
            // The person has gone on since the program made it.
            return;
        }
        match wire::form(&told["form"].to_string()) {
            Ok(next) => {
                form.set(Some(next));
                if told["new"] == true || told["focus"].is_string() {
                    first.set(told["focus"].as_str().map(str::to_owned));
                }
                send(&json!({ "shown": true }));
            }
            Err(why) => {
                leptos::logging::error!("An add-in's dialog box: {why}");
                send(&json!({ "failed": why }));
            }
        }
    };
    let hear = Closure::<dyn FnMut(JsValue)>::new(hear);
    carrier("listen", hear.as_ref());
    // The page has one of these for as long as it is there.
    hear.forget();
    let answer = move |pressed: i32| {
        message.set(None);
        send(&json!({ "answered": pressed }));
    };
    view! {
        <Show when=move || open.get()>
            {
                let title = Memo::new(move |_| form.with(|form| form.as_ref().map(|form| form.title.clone()).unwrap_or_default()));
                dialog(session, title, form, failed, first.into(), ready, tell, move || tell(json!({ "event": "cancel" })))
            }
        </Show>
        {move || message.get().map(|(text, buttons)| crate::dialog::addin_message(text, buttons, answer))}
    }
}

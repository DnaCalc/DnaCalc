//! The dialog box of a C API add-in (`DIALOG.BOX`), while its command waits for the person. The program sends the form and
//! hears each thing the person does in it (`desktop:dialog:` in desktop-bridge.js), as the add-in's modal panes do.

use crate::form_panes::dialog;
use dna_forms::{Form, wire};
use leptos::prelude::*;
use web_sys::js_sys;
use leptos::wasm_bindgen::{JsCast, JsValue, closure::Closure};
use serde_json::{Value, json};

/// Send the program something about the dialog box.
fn send(said: &Value) {
    let desktop = js_sys::Reflect::get(&window(), &JsValue::from_str("__dnacalcDesktop"));
    let command = desktop.and_then(|desktop| js_sys::Reflect::get(&desktop, &JsValue::from_str("command")));
    if let Ok(Ok(command)) = command.map(|command| command.dyn_into::<js_sys::Function>()) {
        let _ = command.call1(&JsValue::NULL, &JsValue::from_str(&format!("dialog:{said}")));
    }
}

pub fn mount(session: crate::Session) -> impl IntoView {
    let (form, failed, first) = (RwSignal::new(None::<Form>), RwSignal::new(None::<String>), RwSignal::new(None::<String>));
    let open = Memo::new(move |_| form.with(Option::is_some));
    let ready = crate::pane_form::ready();
    let sent = StoredValue::new(0u64);
    let tell = move |event: Value| {
        sent.update_value(|sent| *sent += 1);
        send(&json!({ "number": sent.get_value(), "event": event }));
    };
    let hear = move |event: web_sys::Event| {
        let text = js_sys::Reflect::get(&event, &JsValue::from_str("detail")).ok().and_then(|detail| detail.as_string());
        let told: Value = text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        if told["form"].is_null() {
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
            Err(why) => send(&json!({ "failed": why })),
        }
    };
    let hear = Closure::<dyn FnMut(web_sys::Event)>::new(hear);
    let _ = window().add_event_listener_with_callback("dnacalc-desktop-dialog", hear.as_ref().unchecked_ref());
    // The page has one of these for as long as it is there.
    hear.forget();
    view! {
        <Show when=move || open.get()>
            {
                let title = Memo::new(move |_| form.with(|form| form.as_ref().map(|form| form.title.clone()).unwrap_or_default()));
                dialog(session, title, form, failed, first.into(), ready, tell, move || tell(json!({ "event": "cancel" })))
            }
        </Show>
    }
}

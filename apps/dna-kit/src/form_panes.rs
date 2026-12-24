//! The task panes in which C API add-ins show forms, beside the view.
//!
//! The add-in says what the form is and the host passes it on as JSON text (`dna_forms::wire`). What the person
//! does goes back the same way, numbered from 1. A form names the last number that the add-in knew of when it
//! made it. One that is behind waits here, or it would take back what the person has typed since.
//!
//! In place of a form the add-in can give a web page, and then messages for its script (xlcall.h). The page is shown in
//! the frame of Office Add-ins, sandboxed and without a network.

use crate::Session;
use crate::office_panes::{POINTS, edge, frame_address};
use crate::pane_form::{KeyInput, ready, watched};
use calc_skin::{Pane, SurfaceBody, SurfaceId, SurfaceInput};
use dna_forms::{Form, FormView, Handle, wire};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, closure::Closure};
use leptos::web_sys::js_sys::{Array, Uint8Array};
use serde_json::{Value, json};
use web_sys::{HtmlIFrameElement, MessageChannel, MessageEvent, MessagePort};

/// The open panes, side by side.
pub fn mount(session: Session) -> impl IntoView {
    let panes = Memo::new(move |_| {
        let panes = session.surfaces().into_iter().filter_map(|surface| match surface.body {
            SurfaceBody::Pane(pane) if pane.content.0.starts_with("form:") => Some((surface.id, pane)),
            _ => None,
        });
        panes.collect::<Vec<_>>()
    });
    view! {
        <For each=move || panes.with(|panes| panes.iter().map(|(id, _)| *id).collect::<Vec<_>>()) key=|id| *id
            children=move |id| {
                let title = Memo::new(move |before: Option<&String>| {
                    let now = panes.with(|panes| panes.iter().find(|(open, _)| *open == id).map(|(_, pane)| pane.title.clone()));
                    now.or_else(|| before.cloned()).unwrap_or_default()
                });
                let size = untrack(|| panes.with(|panes| panes.iter().find(|(open, _)| *open == id).map(|(_, Pane { size, .. })| *size)));
                pane(session, id, title, f64::from(size.unwrap_or_default()) / POINTS)
            }/>
    }
}

fn pane(session: Session, id: SurfaceId, title: Memo<String>, width: f64) -> impl IntoView {
    let ready = ready();
    let (width, sizing) = (RwSignal::new(width), RwSignal::new(None));
    let (form, failed) = (RwSignal::new(None::<Form>), RwSignal::new(None::<String>));
    let html = RwSignal::new(None::<String>);
    let page = Memo::new(move |_| html.get());
    let port = StoredValue::new_local(None::<MessagePort>);
    let sent = StoredValue::new(0u64);
    let element = NodeRef::<leptos::html::Div>::new();
    let room = watched(element);

    let post = move |text: Value| {
        session.surface_input(id, SurfaceInput::Posted(text.to_string()), move |taken| {
            if let Err(why) = taken {
                failed.try_set(Some(crate::refusal_text(why)));
            }
        });
    };
    let tell = move |event: Value| {
        sent.update_value(|sent| *sent += 1);
        post(json!({ "number": sent.get_value(), "event": event }));
    };
    post(json!({ "ready": true }));
    Effect::new(move |_| {
        for text in session.take_pane_posts(id) {
            let posted: Value = serde_json::from_str(&text).unwrap_or_default();
            if let Some(why) = posted["error"].as_str() {
                failed.set(Some(why.to_owned()));
            }
            match posted["form"].as_str().and_then(|text| text.split_once(':')) {
                Some(("html", text)) => {
                    failed.set(None);
                    html.set(Some(text.to_owned()));
                    continue;
                }
                Some(("message", text)) => {
                    port.with_value(|port| port.as_ref().map(|port| port.post_message(&text.into())));
                    continue;
                }
                _ => {}
            }
            let Some(text) = posted["form"].as_str().filter(|_| posted["seen"].as_u64() >= Some(sent.get_value())) else { continue };
            match wire::form(text) {
                Ok(next) => {
                    failed.set(None);
                    form.set(Some(next));
                }
                Err(why) => failed.set(Some(format!("The add-in's form can't be shown: {why}"))),
            }
        }
    });
    // Once there is a form, the add-in hears how much room the pane gives it, and of each change of that.
    let shown = Memo::new(move |_| form.with(Option::is_some));
    let given = Memo::new(move |_| room.get());
    Effect::new(move |_| {
        let (width, height) = given.get();
        if shown.get() && width > 0. && height > 0. && sizing.get().is_none() {
            tell(wire::resized(width, height));
        }
    });
    let on_event = Callback::new(move |event| {
        if let Some(event) = wire::event(&event) {
            tell(event);
        }
    });
    // Escape gives the keys back to the sheet. An open list takes it first.
    let on_key = Callback::new(move |(input, _): (KeyInput, Option<String>)| {
        let leaves = input.key == "Escape";
        if leaves {
            to_sheet();
        }
        leaves
    });
    let said = Callback::new(move |text: String| tell(json!({ "event": "message", "text": text })));
    let close = move |_| session.surface_input(id, SurfaceInput::Closed, |_| {});
    view! {
        <aside class="dna-office-pane" class:is-sizing=move || sizing.get().is_some() aria-label=title
            data-dnacalc="add-in-pane" style:width=move || format!("{}px", width.get())>
            {edge(session, id, width, sizing)}
            <header>
                <h2>{title}</h2>
                <button type="button" aria-label="Close the pane" data-dnacalc="add-in-pane-close" on:click=close>"×"</button>
            </header>
            {move || failed.get().map(|why| view! { <p role="alert">{why}</p> })}
            {move || page.get().map(|page| web_page(page, title, port, said))}
            <div class="dna-office-pane-form" node_ref=element hidden=move || page.with(Option::is_some)>
                <Show when=move || ready.get() && shown.get()>
                    <FormView form=Signal::derive(move || form.get().unwrap_or_else(empty)) handle=Handle::default()
                        on_event=on_event on_key=on_key beside=true/>
                </Show>
            </div>
        </aside>
    }
}

/// Give the keys to the sheet.
fn to_sheet() {
    if let Some(stage) = document().query_selector(".dna-book-stage").ok().flatten()
        && let Ok(stage) = stage.dyn_into::<web_sys::HtmlElement>()
    {
        let _ = stage.focus();
    }
}

/// The frame with an add-in's web page. `port` becomes this side of its channel.
fn web_page(page: String, title: Memo<String>, port: StoredValue<Option<MessagePort>, LocalStorage>, said: Callback<String>) -> AnyView {
    // What the page's script has, before any of its own: the messages of Microsoft's WebView2, so that a page made
    // for a task pane in Excel stays as it is. Messages wait until the page listens. Values travel as JSON.
    const CLIENT: &str = r#"(() => {
        const port = window.__dnaOfficePort, early = [], webview = new EventTarget();
        delete window.__dnaOfficePort;
        let listens = false;
        const hear = text => webview.dispatchEvent(new MessageEvent("message", { data: JSON.parse(text) }));
        const listen = webview.addEventListener;
        webview.addEventListener = (kind, ...rest) => {
            listen.call(webview, kind, ...rest);
            if (kind !== "message" || listens) return;
            listens = true;
            queueMicrotask(() => early.splice(0).forEach(hear));
        };
        webview.postMessage = value => port.postMessage(JSON.stringify(value) ?? "null");
        port.onmessage = ({ data }) => { if (listens && !early.length) hear(data); else early.push(data); };
        // Escape gives the keys back to the sheet, unless the page used it. The page's own messages are texts.
        addEventListener("keydown", event => { if (event.key === "Escape" && !event.defaultPrevented) port.postMessage(null); });
        (window.chrome ??= {}).webview = webview;
    })();"#;
    let Some((address, channel)) = frame_address().zip(MessageChannel::new().ok()) else {
        return view! { <p role="alert">"This program cannot show an add-in's web page."</p> }.into_any();
    };
    let receive = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        if let Some(text) = event.data().as_string() {
            said.run(text);
        } else {
            to_sheet();
        }
    });
    let ours = channel.port1();
    ours.set_onmessage(Some(receive.as_ref().unchecked_ref()));
    port.set_value(Some(ours.clone()));
    let held = StoredValue::new_local((receive, ours));
    on_cleanup(move || {
        held.try_with_value(|(_, port)| {
            port.set_onmessage(None);
            port.close();
        });
    });
    let mut other = Some(channel.port2());
    // The empty frame loads, and then once more with the add-in's page written over it, when nothing is left to give.
    let loaded = move |event: leptos::ev::Event| {
        let frame = event.target().and_then(|frame| frame.dyn_into::<HtmlIFrameElement>().ok());
        let Some((window, other)) = frame.and_then(|frame| frame.content_window()).zip(other.take()) else { return };
        let start = json!({ "start": "pane.html", "client": CLIENT, "files": [{ "name": "pane.html", "length": page.len() }] });
        let bytes = Uint8Array::from(page.as_bytes()).buffer();
        let _ = window.post_message_with_transfer(&Array::of2(&start.to_string().into(), &bytes), "*", &Array::of1(&other));
    };
    view! {
        <iframe title=title sandbox="allow-scripts" referrerpolicy="no-referrer" src=address data-dnacalc="add-in-page"
            on:load=loaded></iframe>
    }
    .into_any()
}

fn empty() -> Form {
    Form { title: String::new(), width: 1., height: 1., controls: Vec::new() }
}

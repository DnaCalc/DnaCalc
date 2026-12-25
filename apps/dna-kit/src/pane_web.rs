//! The web pages of add-ins' task panes: one that fills the pane, or one for a control of the pane's form.
//!
//! Each is shown in the frame of Office Add-ins, sandboxed and without a network, and has a channel of its own.

use crate::office_panes::frame_address;
use base64::{Engine, engine::general_purpose::STANDARD};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, closure::Closure};
use leptos::web_sys::js_sys::{Array, Uint8Array};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use web_sys::{HtmlIFrameElement, MessageChannel, MessageEvent, MessagePort};

/// What a page's script has, before any of its own: the messages of Microsoft's WebView2, so that a page made for a
/// task pane in Excel stays as it is. Messages wait until the page listens. Values travel as JSON. A text that begins
/// with "!" goes between the add-in's library and the script that it gave for the page (xlcall.h).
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
    webview.library = { heard() {}, post: value => port.postMessage("!" + JSON.stringify(value)) };
    port.onmessage = ({ data }) => {
        if (data[0] === "!") webview.library.heard(JSON.parse(data.slice(1)));
        else if (listens && !early.length) hear(data);
        else early.push(data);
    };
    // Escape and F6 give the keys back to the sheet, unless the page used them. The page's own messages are texts.
    addEventListener("keydown", event => {
        if (!event.defaultPrevented && (event.key === "Escape" || event.key === "F6")) port.postMessage(null);
    });
    (window.chrome ??= {}).webview = webview;
})();"#;

/// A page and this side of its channel, which ends with it.
#[derive(Clone)]
pub(crate) struct WebPage(Rc<Inner>);

struct Inner {
    address: String,
    port: MessagePort,
    _receive: Closure<dyn FnMut(MessageEvent)>,
    /// What the frame gets when it has loaded: its start, its files one after another, its end of the channel.
    given: RefCell<Option<(String, Vec<u8>, MessagePort)>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.port.set_onmessage(None);
        self.port.close();
    }
}

impl WebPage {
    /// `said` gets what the page posts, or `None` when it gives the keys back. `Err` is for the person.
    pub(crate) fn new(content: Content, said: impl Fn(Option<String>) + 'static) -> Result<Self, String> {
        let shown = frame_address().zip(MessageChannel::new().ok());
        let (address, channel) = shown.ok_or("This program cannot show an add-in's web page.")?;
        let receive = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| said(event.data().as_string()));
        let port = channel.port1();
        port.set_onmessage(Some(receive.as_ref().unchecked_ref()));
        let given = RefCell::new(Some((content.start, content.bytes, channel.port2())));
        Ok(Self(Rc::new(Inner { address, port, _receive: receive, given })))
    }

    /// The channel keeps it until the page is there.
    pub(crate) fn post(&self, text: &str) {
        let _ = self.0.port.post_message(&text.into());
    }

    pub(crate) fn view(&self, title: Memo<String>) -> impl IntoView + use<> {
        let page = self.0.clone();
        let address = page.address.clone();
        // The empty frame loads, and then once more with the add-in's page written over it, when nothing is left to give.
        let loaded = move |event: leptos::ev::Event| {
            let frame = event.target().and_then(|frame| frame.dyn_into::<HtmlIFrameElement>().ok());
            let Some(window) = frame.and_then(|frame| frame.content_window()) else { return };
            let Some((start, bytes, other)) = page.given.take() else { return };
            let bytes = Uint8Array::from(bytes.as_slice()).buffer();
            let _ = window.post_message_with_transfer(&Array::of2(&start.into(), &bytes), "*", &Array::of1(&other));
        };
        view! {
            <iframe title=title sandbox="allow-scripts allow-forms" referrerpolicy="no-referrer" src=address data-dnacalc="add-in-page"
                on:load=loaded></iframe>
        }
    }
}

/// The files of a page, as office-frame.html takes them.
pub(crate) struct Content {
    start: String,
    bytes: Vec<u8>,
}

impl Content {
    /// One page with everything inside it.
    pub(crate) fn page(text: &str) -> Self {
        let file = json!({ "name": "pane.html", "length": text.len() });
        let start = json!({ "start": "pane.html", "client": CLIENT, "files": [file] });
        Self { start: start.to_string(), bytes: text.as_bytes().to_vec() }
    }

    /// From the JSON after "web#id:".
    pub(crate) fn files(text: &str) -> Result<Self, String> {
        let json: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let (mut files, mut bytes) = (Vec::new(), Vec::new());
        for (name, file) in json["files"].as_object().ok_or("files is not an object")? {
            let file = file.as_str().and_then(|text| STANDARD.decode(text).ok()).ok_or_else(|| format!("{name} is not in base64"))?;
            files.push(json!({ "name": name, "length": file.len() }));
            bytes.extend(file);
        }
        let start = json["start"].as_str().filter(|start| json["files"].get(start).is_some()).ok_or("start is none of the files")?;
        let client = format!("{CLIENT}\n{}", json["script"].as_str().unwrap_or_default());
        Ok(Self { start: json!({ "start": start, "client": client, "files": files }).to_string(), bytes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn the_files_of_a_page_go_one_after_another() {
        let content = Content::files(r#"{"start":"b.html","files":{"a.js":"YWJj","b.html":"PGI+"},"script":"1"}"#).unwrap();
        assert_eq!(content.bytes, b"abc<b>");
        let start: Value = serde_json::from_str(&content.start).unwrap();
        assert_eq!(start["files"], json!([{ "name": "a.js", "length": 3 }, { "name": "b.html", "length": 3 }]));
        assert!(start["client"].as_str().unwrap().ends_with("\n1"));
        assert!(Content::files(r#"{"start":"c.html","files":{}}"#).is_err());
    }
}

//! The workbook page's way to the system clipboard (dc-drsgm), through the browser: the same in a
//! browser tab and in DNA Calc's WebView2. Copy writes with the asynchronous Clipboard API (the
//! copy command as a fallback); Ctrl+V's paste event carries the clipboard's text with no
//! permission asked; Paste from a button reads it, which a browser may ask the user to allow.

use dna_kit::Session;

/// Joins the session to the system clipboard and listens for the paste events its Ctrl+V awaits.
pub(super) fn install(session: Session, read_table: dna_kit::system_clipboard::ReadTable) {
    #[cfg(target_arch = "wasm32")]
    {
        use dna_kit::system_clipboard::{self, Bridge};
        use leptos::prelude::*;
        use std::rc::Rc;
        system_clipboard::attach(session, Bridge { write: Rc::new(write), read: Some(Rc::new(read)) });
        let paste = window_event_listener(leptos::ev::paste, move |event| {
            if !system_clipboard::paste_deferred(session) {
                return;
            }
            let Some(data) = event.clipboard_data() else {
                system_clipboard::paste_event_missed(session);
                return;
            };
            let html = data.get_data("text/html").unwrap_or_default();
            let taken = match read_table(&html) {
                Ok(None) => {
                    let text = data.get_data("text/plain").unwrap_or_default();
                    if text.is_empty() && !html.is_empty() {
                        system_clipboard::paste_table_event(session, Err("The clipboard HTML has no table".into()))
                    } else {
                        system_clipboard::paste_event(session, text)
                    }
                }
                Ok(Some(rows)) => system_clipboard::paste_table_event(session, Ok(rows)),
                Err(reason) => system_clipboard::paste_table_event(session, Err(reason)),
            };
            if taken {
                event.prevent_default();
            }
        });
        on_cleanup(move || paste.remove());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (session, read_table);
}

/// After a key the session left to the browser: when it was a Ctrl+V and no paste event follows,
/// Paste runs inside the workbook, so the key is never lost.
pub(super) fn after_key(session: Session) {
    #[cfg(target_arch = "wasm32")]
    if dna_kit::system_clipboard::paste_deferred(session) {
        leptos::prelude::set_timeout(
            move || {
                dna_kit::system_clipboard::paste_event_missed(session);
            },
            std::time::Duration::from_millis(300),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = session;
}

#[cfg(target_arch = "wasm32")]
fn write(text: String, done: Box<dyn FnOnce(bool)>) {
    use leptos::wasm_bindgen::{JsValue, closure::Closure};
    let Some(window) = leptos::web_sys::window() else { return done(false) };
    let promise = window.navigator().clipboard().write_text(&text);
    let once = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
    let refused = once.clone();
    let taken = Closure::once(move |_: JsValue| {
        if let Some(done) = once.borrow_mut().take() {
            done(true);
        }
    });
    let failed = Closure::once(move |_: JsValue| {
        if let Some(done) = refused.borrow_mut().take() {
            done(copy_by_command(&text));
        }
    });
    let _ = promise.then2(&taken, &failed);
    taken.forget();
    failed.forget();
}

/// The browser's copy command with the text in its copy event: works while the key that asked for
/// the copy still counts as the user's action.
#[cfg(target_arch = "wasm32")]
fn copy_by_command(text: &str) -> bool {
    use leptos::wasm_bindgen::{JsCast, closure::Closure};
    use leptos::web_sys::{ClipboardEvent, EventTarget, HtmlDocument};
    let Some(document) = leptos::web_sys::window().and_then(|window| window.document()) else {
        return false;
    };
    let written = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = written.clone();
    let owned = text.to_owned();
    let listener = Closure::<dyn FnMut(ClipboardEvent)>::new(move |event: ClipboardEvent| {
        if let Some(data) = event.clipboard_data()
            && data.set_data("text/plain", &owned).is_ok()
        {
            event.prevent_default();
            event.stop_immediate_propagation();
            seen.set(true);
        }
    });
    let target: &EventTarget = document.as_ref();
    let callback = listener.as_ref().unchecked_ref();
    let _ = target.add_event_listener_with_callback_and_bool("copy", callback, true);
    let ran = document.dyn_ref::<HtmlDocument>().and_then(|html| html.exec_command("copy").ok()).unwrap_or(false);
    let _ = target.remove_event_listener_with_callback_and_bool("copy", callback, true);
    ran && written.get()
}

#[cfg(target_arch = "wasm32")]
fn read(done: Box<dyn FnOnce(Option<String>)>) {
    use leptos::wasm_bindgen::{JsValue, closure::Closure};
    let Some(window) = leptos::web_sys::window() else { return done(None) };
    let promise = window.navigator().clipboard().read_text();
    let once = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
    let refused = once.clone();
    let read = Closure::once(move |text: JsValue| {
        if let Some(done) = once.borrow_mut().take() {
            done(Some(text.as_string().unwrap_or_default()));
        }
    });
    let failed = Closure::once(move |_: JsValue| {
        if let Some(done) = refused.borrow_mut().take() {
            done(None);
        }
    });
    let _ = promise.then2(&read, &failed);
    read.forget();
    failed.forget();
}

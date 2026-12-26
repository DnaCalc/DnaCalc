//! Connect Classic to the browser or desktop WebView2 clipboard. Both Paste
//! routes decode the same table before the session queues the command.

use dna_formula_ui::clipboard::{TEXT_LIMIT, decode_html, read_system, session_nonce, write_system};
use dna_kit::Session;
use dna_kit::system_clipboard::{self, Bridge, Input, Output};
use leptos::prelude::*;
use std::rc::Rc;
use wasm_bindgen_futures::spawn_local;

pub fn install(session: Session) {
    let identity = session_nonce();
    system_clipboard::number_copies_from(session, js_sys::Date::now() as u64 * 1000);
    system_clipboard::attach(session, Bridge {
        write: Rc::new(move |output, done| write(output, &identity, done)),
        read: Some(Rc::new(move |done| {
            spawn_local(async move {
                done(read_system().await.ok().map(|(text, html)| decode(text, &html)));
            });
        })),
    });
    let paste = window_event_listener(leptos::ev::paste, move |event| {
        if !system_clipboard::paste_deferred(session) {
            return;
        }
        let Some(data) = event.clipboard_data() else {
            system_clipboard::paste_event_missed(session);
            return;
        };
        let html = data.get_data("text/html").unwrap_or_default();
        let text = data.get_data("text/plain").unwrap_or_default();
        if system_clipboard::paste_event(session, decode(text, &html)) {
            event.prevent_default();
        }
    });
    on_cleanup(move || paste.remove());
}

fn decode(text: String, html: &str) -> Input {
    match decode_html(html) {
        Ok(Some(table)) => {
            // Another window of the program can have copied the cells. Its page numbers its copies apart from ours.
            Input::Table { rows: table.rows, styles: table.styles, copy: table.token.map(|(_, id)| id) }
        }
        Ok(None) if text.is_empty() && !html.is_empty() => Input::Rejected("The clipboard HTML has no table".into()),
        Ok(None) => Input::Text(text),
        Err(reason) => Input::Rejected(reason),
    }
}

fn write(output: Output, identity: &str, done: Box<dyn FnOnce(bool)>) {
    let Output { id, text, rows } = output;
    // Keep plain text available for an empty band or a table too large for our own decoder.
    let mut html = if rows.is_empty() || identity.is_empty() || text.len() > TEXT_LIMIT {
        String::new()
    } else {
        calc_skin::clipboard::encode_html(&rows, id, identity)
    };
    if html.len() > TEXT_LIMIT {
        html.clear();
    }
    spawn_local(async move {
        let written = if html.is_empty() {
            let clipboard = window().navigator().clipboard();
            js_sys::Reflect::get(&clipboard, &"writeText".into()).is_ok_and(|method| method.is_function())
                && wasm_bindgen_futures::JsFuture::from(clipboard.write_text(&text)).await.is_ok()
        } else {
            write_system(&text, &html).await.is_ok()
        };
        done(written || copy_by_command(text, html));
    });
}

/// The browser's copy command with the text in its copy event: works while the key that asked for
/// the copy still counts as the user's action.
fn copy_by_command(text: String, html: String) -> bool {
    use leptos::wasm_bindgen::{JsCast, closure::Closure};
    use leptos::web_sys::{ClipboardEvent, EventTarget, HtmlDocument};
    let Some(document) = leptos::web_sys::window().and_then(|window| window.document()) else {
        return false;
    };
    let written = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = written.clone();
    let listener = Closure::<dyn FnMut(ClipboardEvent)>::new(move |event: ClipboardEvent| {
        if let Some(data) = event.clipboard_data()
            && data.set_data("text/plain", &text).is_ok()
        {
            if !html.is_empty() {
                let _ = data.set_data("text/html", &html);
            }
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

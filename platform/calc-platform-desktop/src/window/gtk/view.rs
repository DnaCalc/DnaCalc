//! The page's view as GTK's window holds it.
use super::shell::Window;
use crate::window::webview::page_origin;
use gtk::prelude::*;
use webkit2gtk::{HitTestResultExt, InputMethodContextExt, PermissionRequestExt, WebViewExt};
use wry::{WebViewBuilderExtUnix, WebViewExtUnix};

pub(in crate::window) fn build(builder: wry::WebViewBuilder<'_>, window: &Window, clipboard: Option<String>) -> wry::Result<wry::WebView> {
    let view = builder.build_gtk(window)?;
    settle(&view.webview(), clipboard);
    Ok(view)
}

/// What `wry` has no word for.
fn settle(view: &webkit2gtk::WebView, clipboard: Option<String>) {
    // The text an input method is composing shows in the cell. wry turns that off.
    if let Some(input) = view.input_method_context() {
        input.set_enable_preedit(true);
    }
    // WebKit's own menu offers Back and Reload, which would lose the workbook. In a text field it has Cut, Copy and
    // Paste, and stays.
    view.connect_context_menu(|_, _, _, at| !at.context_is_editable());
    // For the page at the origin `clipboard` alone.
    view.connect_permission_request(move |view, request| {
        let own = clipboard.is_some() && view.uri().and_then(|uri| page_origin(&uri)) == clipboard.as_deref().and_then(page_origin);
        let reads = own && request.type_().name() == "WebKitClipboardPermissionRequest";
        if reads {
            request.allow();
        }
        reads
    });
}

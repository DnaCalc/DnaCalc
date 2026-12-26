//! The page's view as AppKit's window holds it.
use super::shell::Window;
use std::ptr::NonNull;
use wry::raw_window_handle::{AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};

struct Holder<'a>(&'a Window);

impl HasWindowHandle for Holder<'_> {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let view = self.0.contentView().ok_or(HandleError::Unavailable)?;
        let view = NonNull::from(&*view).cast();
        // SAFETY: the window keeps its content view while the handle is in use.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(AppKitWindowHandle::new(view))) })
    }
}

/// WKWebView asks for no leave to read the clipboard after a click or a key; what it asks otherwise is Paste on a small
/// button of the system's own.
pub(in crate::window) fn build(builder: wry::WebViewBuilder<'_>, window: &Window, _clipboard: Option<String>) -> wry::Result<wry::WebView> {
    builder.build(&Holder(window))
}

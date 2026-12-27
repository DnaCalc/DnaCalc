//! The window, the dialogs and the events of a Linux desktop: GTK 3, which WebKitGTK 4.1 is made for.
pub mod desktop;
pub mod clipboard;
pub mod dialogs;
pub mod http;
pub(super) mod shell;
pub(super) mod view;

use gtk::glib::{self, ControlFlow, MainContext, SourceId};
use std::time::Duration;

/// Handles one of the window system's events, for which it waits if `wait`. Whether there was one.
pub(super) fn turn(wait: bool) -> bool {
    MainContext::default().iteration(wait)
}

/// Ends the wait of [`turn`] on the window's thread, from any thread.
pub(super) fn wake() {
    MainContext::default().wakeup();
}

/// Calls something again and again while [`turn`] runs on this thread.
pub(super) struct Timer(Option<SourceId>);

impl Timer {
    pub(super) fn start(every: Duration, call: impl Fn() + 'static) -> Self {
        Self(Some(glib::timeout_add_local(every, move || {
            call();
            ControlFlow::Continue
        })))
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        if let Some(source) = self.0.take() {
            source.remove();
        }
    }
}

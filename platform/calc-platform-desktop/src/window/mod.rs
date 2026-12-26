//! The desktop shell away from Windows: the same names as `shell.rs`, `webview.rs`, `dialogs.rs`, `winhttp.rs` and
//! `background.rs` there, so an application is written once. The page runs in the system's own web view through `wry`
//! (`webview.rs`), WebKitGTK on Linux and WKWebView on a Mac. The window, the dialogs and the events are GTK's
//! (`gtk/`) or AppKit's (`mac/`).
//!
//! Built with the feature `window`, because a Linux build needs WebKitGTK's headers.
//!
//! What has been tried on a Mac: docs/plan/MAC_PLAN.md.
mod messages;
mod webview;

#[cfg(target_os = "linux")]
#[path = "gtk/mod.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
mod system;

pub use messages::{Background, ThreadMessage, TimerWatch, pump_window_messages, run_message_loop};
pub use system::shell::{CloseHandler, Shell, client_size, enable_window, set_window_title, show_window, window_active, window_visible};
pub use system::{clipboard, dialogs, http};
pub use webview::{Characters, StartingWebView, WebView, WebViewOptions, runtime_version};
/// What only a Linux desktop has: which one it is, and its themes.
#[cfg(target_os = "linux")]
pub use system::desktop;
/// What Finder, the Dock and a Mac's menu bar ask of the program.
#[cfg(target_os = "macos")]
pub use system::shell::{Asked, take_asked};

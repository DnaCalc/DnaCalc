//! The window, the dialogs and the events of a Mac: AppKit. docs/plan/MAC_PLAN.md says what has been tried on a Mac.
pub mod clipboard;
pub mod dialogs;
pub mod http;
pub(super) mod shell;
mod title_bar;
pub(super) mod view;

use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRunLoop, NSRunLoopCommonModes, NSTimer, NSURL};
use std::{path::PathBuf, ptr::NonNull, time::Duration};

/// The key that Escape is on every keyboard.
const ESCAPE: u16 = 53;

pub(super) fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("a Mac's windows belong to the first thread of the program")
}

/// The path of a file the system names. A Mac takes the accents of a file's name apart (`e` and U+0301 for `\u{e9}`), and
/// a workbook has to have the name it has on Windows. A disk that tells the two apart keeps the system's.
pub(super) fn path_of(url: &NSURL) -> Option<PathBuf> {
    let apart = url.path()?;
    let whole = PathBuf::from(apart.precomposedStringWithCanonicalMapping().to_string());
    let apart = PathBuf::from(apart.to_string());
    Some(if apart.exists() && !whole.exists() { apart } else { whole })
}

/// Handles one of the window system's events, for which it waits if `wait`. Whether there was one.
pub(super) fn turn(wait: bool) -> bool {
    let app = NSApplication::sharedApplication(main_thread());
    let until = if wait { NSDate::distantFuture() } else { NSDate::distantPast() };
    // SAFETY: the mode is one of the system's constants.
    let mode = unsafe { NSDefaultRunLoopMode };
    let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true) else {
        return false;
    };
    if event.r#type() == NSEventType::KeyDown && event.keyCode() == ESCAPE {
        super::messages::escape_pressed();
    }
    app.sendEvent(&event);
    app.updateWindows();
    true
}

/// Ends the wait of [`turn`]. From another thread it does nothing: the application's timer ends the wait there, some
/// milliseconds later.
pub(super) fn wake() {
    let Some(first) = MainThreadMarker::new() else { return };
    let empty = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined, NSPoint::ZERO, NSEventModifierFlags::empty(), 0.0, 0, None, 0, 0, 0,
    );
    if let Some(empty) = empty {
        NSApplication::sharedApplication(first).postEvent_atStart(&empty, true);
    }
}

/// Calls something again and again while [`turn`] runs on this thread. In the common modes, so also while the person
/// resizes the window or holds a menu open.
pub(super) struct Timer(Retained<NSTimer>);

impl Timer {
    pub(super) fn start(every: Duration, call: impl Fn() + 'static) -> Self {
        let ticked = RcBlock::new(move |_: NonNull<NSTimer>| {
            call();
            wake();
        });
        // SAFETY: the block runs on this thread, whose run loop has the timer, and the modes are the system's constant.
        let timer = unsafe {
            let timer = NSTimer::timerWithTimeInterval_repeats_block(every.as_secs_f64(), true, &ticked);
            NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            timer
        };
        Self(timer)
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.0.invalidate();
    }
}

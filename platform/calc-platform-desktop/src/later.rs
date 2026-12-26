//! Calls that wait until WebView2 has finished the event it is in. While one of its events is being handled, it raises no
//! other, also not in a message loop of ours (Microsoft Learn, "Threading model for WebView2 apps", reentrancy). An add-in's
//! command that a page asked for would hear nothing from the page: not Escape, and not what is done in its dialog box.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GWLP_WNDPROC, HWND_MESSAGE, PostMessageW, SetWindowLongPtrW, WM_APP,
};

thread_local! {
    static CALLS: RefCell<VecDeque<Box<dyn FnOnce()>>> = const { RefCell::new(VecDeque::new()) };
    static WINDOW: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
}

unsafe extern "system" fn procedure(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    if message != WM_APP {
        return unsafe { DefWindowProcW(window, message, first, second) };
    }
    let call = CALLS.with_borrow_mut(VecDeque::pop_front);
    if let Some(call) = call {
        call();
    }
    0
}

/// Run `call` from this thread's message loop, after the calls that wait already.
pub(crate) fn later(call: impl FnOnce() + 'static) {
    if WINDOW.get().is_null() {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let none = std::ptr::null_mut();
        // SAFETY: the class is one of Windows' own, and the window lives as long as its thread.
        let window = unsafe { CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, none, none, std::ptr::null()) };
        if !window.is_null() {
            unsafe { SetWindowLongPtrW(window, GWLP_WNDPROC, procedure as *const () as isize) };
        }
        WINDOW.set(window);
    }
    CALLS.with_borrow_mut(|calls| calls.push_back(Box::new(call)));
    let window = WINDOW.get();
    // Without a window, or with a full queue, the calls that wait run now.
    if window.is_null() || unsafe { PostMessageW(window, WM_APP, 0, 0) } == 0 {
        while let Some(call) = CALLS.with_borrow_mut(VecDeque::pop_front) {
            call();
        }
    }
}

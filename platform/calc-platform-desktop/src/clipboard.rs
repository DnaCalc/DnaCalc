//! The text on the system's clipboard, for a macro's `MSForms.DataObject`. A page has its own way to the clipboard.
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData},
        LibraryLoader::GetModuleHandleW,
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        Ole::CF_UNICODETEXT,
    },
    UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
};

/// The clipboard while this program has it open. Its owner is a window of its own: a text put there without one is lost.
struct Open(HWND);

impl Open {
    fn new() -> Result<Self, String> {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a window of a system class that receives messages only.
        let window = unsafe {
            CreateWindowExW(
                0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()), std::ptr::null(),
            )
        };
        // Another program may have it for a moment.
        for attempt in 0..10 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            // SAFETY: `window` belongs to this thread, or is null.
            if unsafe { OpenClipboard(window) } != 0 {
                return Ok(Self(window));
            }
        }
        let why = std::io::Error::last_os_error();
        // SAFETY: made above.
        unsafe { DestroyWindow(window) };
        Err(format!("the clipboard is in use by another program: {why}"))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: `new` opened the clipboard for this window.
        unsafe {
            CloseClipboard();
            DestroyWindow(self.0);
        }
    }
}

/// The text on the clipboard, if it has one.
pub fn text() -> Option<String> {
    let _open = Open::new().ok()?;
    // SAFETY: the clipboard is open, so its memory stays while it is read, at most to the size it has.
    unsafe {
        let memory = GetClipboardData(u32::from(CF_UNICODETEXT));
        let units = GlobalLock(memory).cast::<u16>();
        if units.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(units, GlobalSize(memory) / 2);
        let text = String::from_utf16_lossy(units.split(|unit| *unit == 0).next().unwrap_or_default());
        GlobalUnlock(memory);
        Some(text)
    }
}

/// Puts `text` on the clipboard in place of all that is there.
pub fn set_text(text: &str) -> Result<(), String> {
    let failed = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let _open = Open::new()?;
    // SAFETY: the memory has room for `units`, and is the clipboard's once SetClipboardData has taken it.
    unsafe {
        if EmptyClipboard() == 0 {
            return Err(failed("the clipboard could not be emptied"));
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        let place = GlobalLock(memory).cast::<u16>();
        if place.is_null() {
            return Err(failed("no memory for the clipboard's text"));
        }
        place.copy_from_nonoverlapping(units.as_ptr(), units.len());
        GlobalUnlock(memory);
        if SetClipboardData(u32::from(CF_UNICODETEXT), memory).is_null() {
            let why = failed("the clipboard did not take the text");
            GlobalFree(memory);
            return Err(why);
        }
    }
    Ok(())
}

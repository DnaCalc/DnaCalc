//! Owned top-level form windows for the workbook's STA thread.

use std::{
    cell::Cell,
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::Win32::{
    Foundation::{ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        COLOR_WINDOW, GetMonitorInfoW, GetSysColorBrush, MONITOR_DEFAULTTONEAREST, MONITORINFO,
        MonitorFromWindow,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled},
        WindowsAndMessaging::*,
    },
};

pub struct FormWindow {
    owner: HWND,
    handle: Rc<Cell<HWND>>,
}

impl FormWindow {
    /// Open a form over the workbook window. `start_up_position` is the form's StartUpPosition:
    /// 1 centres it on the application's window, 2 on that window's whole screen; otherwise Left
    /// and Top place it, and are 0 when never set.
    pub fn open(
        parent: isize,
        caption: &str,
        geometry: [Option<f32>; 4],
        start_up_position: i16,
    ) -> Result<Self, String> {
        let owner = unsafe { GetAncestor(parent as HWND, GA_ROOT) };
        if owner.is_null() || unsafe { IsWindowVisible(owner) } == 0 {
            return Err("The workbook has no visible native window".into());
        }
        let scale = f64::from(unsafe { GetDpiForWindow(owner) }) / 72.0;
        let [left, top, width, height] =
            geometry.map(|value| value.map(|points| (f64::from(points) * scale).round() as i32));
        let (width, height) = (width.unwrap_or(360), height.unwrap_or(240));
        let (left, top) = match centred_on(owner, start_up_position) {
            Some(area) => (
                area.left + (area.right - area.left - width) / 2,
                area.top + (area.bottom - area.top - height) / 2,
            ),
            None => (left.unwrap_or(0), top.unwrap_or(0)),
        };
        let class: Vec<u16> = "DnaCalcUserForm\0".encode_utf16().collect();
        let title: Vec<u16> = caption.encode_utf16().chain(Some(0)).collect();
        let instance = unsafe { GetModuleHandleW(null()) };
        let mut registration: WNDCLASSW = unsafe { std::mem::zeroed() };
        registration.lpfnWndProc = Some(form_proc);
        registration.hInstance = instance;
        registration.lpszClassName = class.as_ptr();
        registration.hCursor = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
        registration.hbrBackground = unsafe { GetSysColorBrush(COLOR_WINDOW) };
        if unsafe { RegisterClassW(&registration) } == 0
            && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let handle = Rc::new(Cell::new(null_mut()));
        // SAFETY: this live Rc outlives the window, including its synchronous destroy callback.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                title.as_ptr(),
                WS_CAPTION | WS_SYSMENU,
                left,
                top,
                width,
                height,
                owner,
                null_mut(),
                instance,
                Rc::as_ptr(&handle).cast(),
            )
        };
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        handle.set(hwnd);
        unsafe { ShowWindow(hwnd, SW_SHOWNORMAL) };
        Ok(Self { owner, handle })
    }

    pub fn visible(&self) -> bool {
        !self.handle.get().is_null()
    }

    /// The window's Left and Top in points.
    pub fn corner(&self) -> Option<[f32; 2]> {
        let mut area: RECT = unsafe { std::mem::zeroed() };
        if !self.visible() || unsafe { GetWindowRect(self.handle.get(), &mut area) } == 0 {
            return None;
        }
        let scale = 72.0 / unsafe { GetDpiForWindow(self.handle.get()) } as f32;
        Some([area.left as f32 * scale, area.top as f32 * scale])
    }

    pub fn close(&self) {
        if self.visible() {
            unsafe { DestroyWindow(self.handle.get()) };
        }
    }

    pub fn set_caption(&self, caption: &str) -> Result<(), String> {
        let caption: Vec<u16> = caption.encode_utf16().chain(Some(0)).collect();
        if unsafe { SetWindowTextW(self.handle.get(), caption.as_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }

    pub fn wait_until_closed(&self) -> Result<(), String> {
        struct RestoreOwner(HWND);
        impl Drop for RestoreOwner {
            fn drop(&mut self) {
                unsafe { EnableWindow(self.0, 1) };
            }
        }
        let _restore = if unsafe { IsWindowEnabled(self.owner) } != 0 {
            unsafe { EnableWindow(self.owner, 0) };
            Some(RestoreOwner(self.owner))
        } else {
            None
        };
        let mut message: MSG = unsafe { std::mem::zeroed() };
        while self.visible() {
            match unsafe { GetMessageW(&mut message, self.handle.get(), 0, 0) } {
                -1 if !self.visible() => break,
                -1 => return Err(std::io::Error::last_os_error().to_string()),
                0 => {
                    unsafe { PostQuitMessage(message.wParam as i32) };
                    return Err("The application is closing".into());
                }
                _ => unsafe {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                },
            }
        }
        Ok(())
    }
}

/// The area StartUpPosition 1 (the owner) or 2 (its whole screen, taskbar included) centres on.
fn centred_on(owner: HWND, start_up_position: i16) -> Option<RECT> {
    let mut area: RECT = unsafe { std::mem::zeroed() };
    match start_up_position {
        1 if unsafe { IsIconic(owner) } == 0 => {
            (unsafe { GetWindowRect(owner, &mut area) } != 0).then_some(area)
        }
        1 | 2 => {
            let mut monitor: MONITORINFO = unsafe { std::mem::zeroed() };
            monitor.cbSize = size_of::<MONITORINFO>() as u32;
            let screen = unsafe { MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST) };
            (unsafe { GetMonitorInfoW(screen, &mut monitor) } != 0).then_some(monitor.rcMonitor)
        }
        _ => None,
    }
}

impl Drop for FormWindow {
    fn drop(&mut self) {
        self.close();
    }
}

unsafe extern "system" fn form_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        // SAFETY: Win32 passes CREATESTRUCTW and the live handle cell from open.
        let create = unsafe { &*(lparam as *const CREATESTRUCTW) };
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize) };
    } else if message == WM_NCDESTROY {
        let handle = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Cell<HWND>;
        if !handle.is_null() {
            // SAFETY: the form window's Rc owns this cell until destruction returns.
            unsafe { (*handle).set(null_mut()) };
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

//! The window of an add-in's custom task pane, and the ActiveX control in it.
//!
//! It is a child of the outermost window, over the page: the page draws the pane's frame and says where the control
//! goes. Windows' own ATL (`atl.dll`) is the control's container.
//!
//! The control's window is made as Office makes it: for the scale of the main display, which Windows stretches on
//! another one. Forms and the workarounds that add-ins carry are made for that.
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CLSIDFromProgID, CLSIDFromString, CoCreateInstance, DISPATCH_PROPERTYPUT, DISPPARAMS,
    IDispatch,
};
use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, HSTRING, IUnknown, Interface, PCWSTR};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::{COLOR_3DFACE, COLOR_BTNTEXT, COLOR_WINDOW, CreateRectRgn, HBRUSH, SYS_COLOR_INDEX, SetWindowRgn},
    System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    },
    UI::{
        HiDpi::*,
        Input::KeyboardAndMouse::{SetFocus, VK_F6},
        WindowsAndMessaging::*,
    },
};
use windows_sys::core::w;

/// ATL's message that offers the control a key before anyone else gets it.
const WM_FORWARDMSG: u32 = 0x037F;
const CLASS: windows_sys::core::PCWSTR = w!("DnaCalcTaskPane");

type Start = unsafe extern "system" fn() -> i32;
type Attach = unsafe extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> i32;

thread_local! {
    /// The panes of this thread, for the message loop.
    static PANES: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
}

pub struct TaskPane {
    window: HWND,
    control: IUnknown,
    /// ATL's side of the control.
    container: Option<IUnknown>,
    shown: Cell<Option<[i32; 4]>>,
    /// The part of the window that shows, from its corner: left, top, right and bottom. `None` for all of it.
    seen: Cell<Option<[i32; 4]>>,
}

/// Until it drops, windows of this thread are made as Office makes those of its panes.
struct OfficeScale(DPI_AWARENESS_CONTEXT);

impl OfficeScale {
    fn new() -> Self {
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE) })
    }
}

impl Drop for OfficeScale {
    fn drop(&mut self) {
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

fn atl() -> Result<Attach, i32> {
    unsafe {
        let atl = LoadLibraryExW(
            w!("atl.dll"),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        // Of no library, `GetProcAddress` would search the program itself.
        if atl.is_null() {
            return Err(E_FAIL);
        }
        let start = GetProcAddress(atl, windows_sys::core::s!("AtlAxWinInit"));
        let attach = GetProcAddress(atl, windows_sys::core::s!("AtlAxAttachControl"));
        let (Some(start), Some(attach)) = (start, attach) else { return Err(E_FAIL) };
        if std::mem::transmute::<unsafe extern "system" fn() -> isize, Start>(start)() == 0 {
            return Err(E_FAIL);
        }
        Ok(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            Attach,
        >(attach))
    }
}

impl TaskPane {
    /// Makes the control `control` (a programmatic id or a class id in braces) in a hidden window of `root`, the
    /// outermost window ([`crate::Shell::hwnd`]). `Err` is an HRESULT.
    pub fn new(root: usize, control: &str) -> Result<Self, i32> {
        let _scale = OfficeScale::new();
        let name = HSTRING::from(control);
        let class = if control.starts_with('{') {
            unsafe { CLSIDFromString(&name) }
        } else {
            unsafe { CLSIDFromProgID(&name) }
        }
        .map_err(|error| error.code().0)?;
        let control: IUnknown = unsafe { CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER) }
            .map_err(|error| error.code().0)?;
        let attach = atl()?;
        let window = unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(DefWindowProcW);
            class.hInstance = instance;
            class.lpszClassName = CLASS;
            class.hbrBackground = (COLOR_WINDOW + 1) as usize as HBRUSH;
            // A second pane finds the class registered; any other failure shows at once below.
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_CONTROLPARENT,
                CLASS,
                std::ptr::null(),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                // Office's has no size either until it lays the pane out, and add-ins read it (dc-3s093).
                0,
                0,
                root as HWND,
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            )
        };
        if window.is_null() {
            // As HRESULT_FROM_WIN32.
            return Err(match unsafe { GetLastError() } {
                0 => E_FAIL,
                code => (0x8007_0000 | (code & 0xffff)) as i32,
            });
        }
        PANES.with_borrow_mut(|panes| panes.push(window));
        let mut pane = Self {
            window,
            control,
            container: None,
            shown: Cell::new(None),
            seen: Cell::new(None),
        };
        let mut container = std::ptr::null_mut();
        let attached = unsafe { attach(pane.control.as_raw(), window, &mut container) };
        if !container.is_null() {
            pane.container = Some(unsafe { IUnknown::from_raw(container) });
        }
        if attached < 0 {
            return Err(attached);
        }
        // ATL says black for both until it is told, and a form that has no colors of its own takes them.
        if let Some(container) = &pane.container {
            for (name, color) in [(w!("BackColor"), COLOR_3DFACE), (w!("ForeColor"), COLOR_BTNTEXT)] {
                // A control that can't be told keeps its own.
                let _ = set_color(container, name, color);
            }
        }
        Ok(pane)
    }

    pub fn control(&self) -> IUnknown {
        self.control.clone()
    }

    /// Shows only the part `seen` of the control's window: left, top, right and bottom from its corner.
    pub fn clip(&self, seen: Option<[i32; 4]>) {
        if self.seen.replace(seen) == seen {
            return;
        }
        unsafe {
            let region = seen.map_or(std::ptr::null_mut(), |[left, top, right, bottom]| CreateRectRgn(left, top, right, bottom));
            // The region is the window's own from here on.
            SetWindowRgn(self.window, region, 1);
        }
    }

    /// Puts the control at `place`: left, top, width and height in pixels of the outermost window's inside, or out of
    /// sight. The keys go back to the page when a pane that has them goes.
    pub fn show(&self, place: Option<[i32; 4]>) {
        if self.shown.replace(place) == place {
            return;
        }
        unsafe {
            match place {
                Some([left, top, width, height]) => {
                    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
                    SetWindowPos(self.window, HWND_TOP, left, top, width, height, flags);
                }
                None => {
                    if has_focus(self.window) {
                        to_page(self.window);
                    }
                    ShowWindow(self.window, SW_HIDE);
                }
            }
        }
    }
}

impl Drop for TaskPane {
    fn drop(&mut self) {
        PANES.with_borrow_mut(|panes| panes.retain(|pane| *pane != self.window));
        self.show(None);
        // The window's end takes the control out of it, and only then the references here go.
        unsafe { DestroyWindow(self.window) };
    }
}

/// Tells the control, through its container, which of Windows' colors it stands among.
fn set_color(container: &IUnknown, name: windows_sys::core::PCWSTR, color: SYS_COLOR_INDEX) -> windows::core::Result<()> {
    /// Marks an `OLE_COLOR` that names one of Windows' colors.
    const SYSTEM_COLOR: u32 = 0x8000_0000;
    let host: IDispatch = container.cast()?;
    let language = 0;
    let (mut member, mut put) = (0, DISPID_PROPERTYPUT);
    let mut value = VARIANT::from(SYSTEM_COLOR | color as u32);
    let given = DISPPARAMS { rgvarg: &mut value, rgdispidNamedArgs: &mut put, cArgs: 1, cNamedArgs: 1 };
    unsafe {
        host.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name), 1, language, &mut member)?;
        host.Invoke(member, &GUID::zeroed(), language, DISPATCH_PROPERTYPUT, &given, None, None, None)
    }
}

fn has_focus(pane: HWND) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    let focus = unsafe { GetFocus() };
    focus == pane || unsafe { IsChild(pane, focus) } != 0
}

/// Gives the keys to the window of the page, which gives them on ([`crate::WebView::sync_parent`]).
fn to_page(pane: HWND) {
    unsafe { SetFocus(GetAncestor(pane, GA_ROOT)) };
}

/// Offers a message to the pane it is for, before it is dispatched. Whether the pane took it.
///
/// An ActiveX control gets Tab, the arrows and its access keys only so. F6 goes from the pane to the sheet, unless the
/// control uses it.
pub(crate) fn takes(message: &MSG) -> bool {
    if !(WM_KEYFIRST..=WM_KEYLAST).contains(&message.message) {
        return false;
    }
    let pane = PANES.with_borrow(|panes| {
        let of = |pane: &&HWND| **pane == message.hwnd || unsafe { IsChild(**pane, message.hwnd) } != 0;
        panes.iter().find(of).copied()
    });
    let Some(pane) = pane else { return false };
    let copy = *message;
    if unsafe { SendMessageW(pane, WM_FORWARDMSG, 0, (&raw const copy) as LPARAM) } != 0 {
        return true;
    }
    let leaves = message.message == WM_KEYDOWN && message.wParam == usize::from(VK_F6);
    if leaves {
        to_page(pane);
    }
    leaves
}

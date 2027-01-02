//! The desktop shell every DNA application starts from: a single-threaded COM apartment, the
//! `XLMAIN > XLDESK > EXCEL7` window chain that add-ins look for in Excel's process, and the
//! message pumps the owning thread runs.
//!
//! The chain is plain windows. What answers an add-in's `WM_GETOBJECT` (the Excel object model of
//! the add-in host) is not this package's business: the owner registers it with
//! [`Shell::set_object_handler`], so the shell has no product dependency.
use crate::start_look::{Rgb, StartLook, place};
use crate::title_bar::TitleBar;
use std::{
    cell::RefCell,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW},
    UI::{
        HiDpi::{
            AdjustWindowRectExForDpi, DPI_HOSTING_BEHAVIOR_MIXED, GetDpiForWindow,
            SetThreadDpiHostingBehavior,
        },
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE},
        WindowsAndMessaging::*,
    },
};

const ROOT_STYLE: WINDOW_STYLE = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;

/// Answers `WM_GETOBJECT` on the innermost window: `(wParam, objectId)` to the `LRESULT`.
pub type ObjectHandler = Rc<dyn Fn(usize, isize) -> isize>;

/// Asks whether the window may close: `false` keeps it open.
pub type CloseHandler = Rc<dyn Fn() -> bool>;

/// Where the windows find their handlers. The window procedure reads it through the windows' user
/// data (the outermost and the innermost window carry the same pointer), so it lives as long as
/// the shell.
#[derive(Default)]
struct Slot {
    object: RefCell<Option<ObjectHandler>>,
    close: RefCell<Option<CloseHandler>>,
    start: RefCell<Option<StartLook>>,
    /// The bar in place of Windows' own.
    bar: std::cell::OnceCell<Box<TitleBar>>,
}

/// Where a window sits when it is not maximized, and whether it is maximized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub maximized: bool,
}

impl Placement {
    /// Whether the rectangle touches a display, so a window saved on a monitor that has gone is
    /// not restored out of sight.
    pub fn is_on_screen(&self) -> bool {
        use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
        let rect = RECT {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        };
        self.right > self.left
            && self.bottom > self.top
            && !unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) }.is_null()
    }
}

/// The window chain, owned by the thread that made it.
pub struct Shell {
    root: HWND,
    workbook: HWND,
    slot: Box<Slot>,
}

unsafe extern "system" fn window(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_GETOBJECT {
        let slot = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Slot;
        if !slot.is_null() {
            // The handler is cloned out before it runs: it may replace itself.
            let handler = unsafe { &*slot }.object.borrow().clone();
            if let Some(handler) = handler {
                return handler(w, l);
            }
        }
    }
    if matches!(message, WM_PAINT | WM_ERASEBKGND | WM_SIZE) {
        let slot = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Slot;
        // The innermost window alone: the outermost has the same slot and nothing of its own to show.
        if !slot.is_null()
            && unsafe { FindWindowExW(hwnd, std::ptr::null_mut(), windows_sys::core::w!("XLDESK"), std::ptr::null()) }.is_null()
            && let Some(look) = &*unsafe { &*slot }.start.borrow()
        {
            match message {
                WM_PAINT => {
                    paint_start(hwnd, look);
                    return 0;
                }
                // WM_PAINT paints the ground too, so nothing flickers.
                WM_ERASEBKGND => return 1,
                _ => _ = unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) },
            }
        }
    }
    if message == WM_CLOSE {
        let slot = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Slot;
        if !slot.is_null() {
            let handler = unsafe { &*slot }.close.borrow().clone();
            if let Some(handler) = handler {
                if !handler() {
                    return 0;
                }
            }
        }
    }
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

/// Paints the start picture ([`StartLook`]) where no browser covers the window.
fn paint_start(hwnd: HWND, look: &StartLook) {
    let color = |[r, g, b]: Rgb| u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16;
    let Some((width, height)) = client_size(hwnd) else { return };
    let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
    let px = |length: i32| length * dpi / 96;
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(hwnd, &mut paint);
        if dc.is_null() {
            return;
        }
        let fill = |left, top, width, height, filled| {
            let brush = CreateSolidBrush(color(filled));
            FillRect(dc, &RECT { left, top, right: left + width, bottom: top + height }, brush);
            DeleteObject(brush);
        };
        fill(0, 0, width, height, look.ground);
        let (left, top) = ((width - px(place::BAR_WIDTH)) / 2, height / 2 + px(place::BAR_TOP));
        fill(left, top, px(place::BAR_WIDTH), px(place::BAR_HEIGHT), look.track());
        fill(left, top, px(place::BAR_FILLED), px(place::BAR_HEIGHT), look.accent);
        let size = px(place::MARK);
        // The program's own icon (icon resource 1). A program without one shows its name alone.
        let icon = LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            std::ptr::without_provenance(1),
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        );
        if !icon.is_null() {
            let (left, top) = ((width - size) / 2, height / 2 + px(place::MARK_TOP));
            DrawIconEx(dc, left, top, icon, size, size, 0, std::ptr::null_mut(), DI_NORMAL);
            DestroyIcon(icon);
        }
        let font = CreateFontW(
            -px(place::NAME_SIZE),
            0,
            0,
            0,
            FW_SEMIBOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            0,
            windows_sys::core::w!("Segoe UI"),
        );
        let before = SelectObject(dc, font);
        SetTextColor(dc, color(look.ink));
        SetBkMode(dc, TRANSPARENT as i32);
        let top = height / 2 + px(place::NAME_TOP);
        let mut line = RECT { left: 0, top, right: width, bottom: top + px(place::NAME_LINE) };
        let name = wide(&look.name);
        DrawTextW(dc, name.as_ptr(), -1, &mut line, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, before);
        DeleteObject(font);
        EndPaint(hwnd, &paint);
    }
}

/// Whether the person has Windows show programs dark. The page asks its browser the same (`prefers-color-scheme`).
pub fn dark_system() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let (mut light, mut size) = (1u32, 4u32);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows_sys::core::w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            windows_sys::core::w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut light).cast(),
            &mut size,
        )
    };
    read == ERROR_SUCCESS && light == 0
}

/// The title bar over the outermost window `hwnd`, if the page draws one.
fn bar_of<'a>(hwnd: HWND) -> Option<&'a TitleBar> {
    let slot = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Slot;
    if slot.is_null() { None } else { unsafe { &*slot }.bar.get().map(|bar| &**bar) }
}

unsafe extern "system" fn chain_window(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_SIZE {
        size_chain_child(hwnd);
    }
    if let Some(bar) = bar_of(hwnd) {
        match message {
            WM_NCCALCSIZE => return bar.make_room(w, l),
            WM_SIZE => bar.place(),
            WM_NCACTIVATE => bar.set_active(w != 0),
            _ => {}
        }
    }
    if message == WM_DPICHANGED && l != 0 {
        let frame = unsafe { &*(l as *const RECT) };
        unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                frame.left,
                frame.top,
                frame.right - frame.left,
                frame.bottom - frame.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        // Its size can be the same at another scale.
        if let Some(bar) = bar_of(hwnd) {
            bar.place();
        }
        return 0;
    }
    unsafe { window(hwnd, message, w, l) }
}

fn size_chain_child(parent: HWND) {
    // The outermost window has the task panes of add-ins as children too, above this one.
    let named = |name| unsafe { FindWindowExW(parent, std::ptr::null_mut(), name, std::ptr::null()) };
    let desk = named(windows_sys::core::w!("XLDESK"));
    let child = if desk.is_null() { named(windows_sys::core::w!("EXCEL7")) } else { desk };
    if !child.is_null()
        && let Some((width, height)) = client_size(parent)
    {
        unsafe { MoveWindow(child, 0, 0, width, height, 1) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

impl Shell {
    /// Enters a single-threaded apartment on this thread and creates the three windows, hidden,
    /// titled `title`.
    pub fn new(title: &str) -> Result<Self, String> {
        let status = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        if status < 0 {
            return Err(format!("CoInitializeEx STA: {status:#x}"));
        }
        // A task pane's window has another scale than this one (task_pane.rs), which its parent must allow.
        let hosting = unsafe { SetThreadDpiHostingBehavior(DPI_HOSTING_BEHAVIOR_MIXED) };
        let shell = Self::windows(title);
        unsafe { SetThreadDpiHostingBehavior(hosting) };
        shell
    }

    fn windows(title: &str) -> Result<Self, String> {
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let mut parent: HWND = std::ptr::null_mut();
        let mut root: HWND = std::ptr::null_mut();
        for name in ["XLMAIN", "XLDESK", "EXCEL7"] {
            let class = wide(name);
            let mut wc: WNDCLASSW = unsafe { std::mem::zeroed() };
            // The EXCEL7 children belong to WebView2. The controller lays them out.
            wc.lpfnWndProc = Some(if name == "EXCEL7" {
                window
            } else {
                chain_window
            });
            wc.hInstance = instance;
            wc.lpszClassName = class.as_ptr();
            if name == "XLMAIN" {
                // The executable's application icon (icon resource 1, which both desktop apps'
                // version.rc name) on the frame: title bar, taskbar button and Alt+Tab. A shared
                // resource icon lets Windows take each size from the resource (the small one too).
                // An executable without it (tests) gets null, the default icon.
                wc.hIcon = unsafe { LoadIconW(instance, std::ptr::without_provenance(1)) };
            }
            if unsafe { RegisterClassW(&wc) } == 0
                && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
            {
                if !root.is_null() {
                    unsafe {
                        DestroyWindow(root);
                    }
                }
                unsafe {
                    CoUninitialize();
                }
                return Err(format!(
                    "RegisterClassW {name}: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    wide(title).as_ptr(),
                    if parent.is_null() {
                        ROOT_STYLE
                    } else {
                        WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS
                    },
                    0,
                    0,
                    640,
                    480,
                    parent,
                    std::ptr::null_mut(),
                    instance,
                    std::ptr::null(),
                )
            };
            if hwnd.is_null() {
                if !root.is_null() {
                    unsafe {
                        DestroyWindow(root);
                    }
                }
                unsafe {
                    CoUninitialize();
                }
                return Err(format!(
                    "CreateWindowExW {name}: {}",
                    std::io::Error::last_os_error()
                ));
            }
            if root.is_null() {
                root = hwnd;
            }
            parent = hwnd;
        }
        size_chain_child(root);
        let slot = Box::<Slot>::default();
        unsafe {
            // On 32-bit Windows this value is an `i32`, elsewhere an `isize`.
            SetWindowLongPtrW(parent, GWLP_USERDATA, (&*slot as *const Slot) as _);
            SetWindowLongPtrW(root, GWLP_USERDATA, (&*slot as *const Slot) as _);
        }
        Ok(Self {
            root,
            workbook: parent,
            slot,
        })
    }

    /// Sets (or with `None` clears) what answers `WM_GETOBJECT` on the innermost window.
    pub fn set_object_handler(&self, handler: Option<ObjectHandler>) {
        *self.slot.object.borrow_mut() = handler;
    }

    /// Sets (or with `None` clears) what decides whether the window may close: the handler runs
    /// when the person closes the window, and a `false` answer keeps it open.
    pub fn set_close_handler(&self, handler: Option<CloseHandler>) {
        *self.slot.close.borrow_mut() = handler;
    }

    /// What the window shows until its page does. It is on the screen as soon as the window is shown.
    pub fn start_with(&self, look: StartLook) {
        *self.slot.start.borrow_mut() = Some(look);
        unsafe { InvalidateRect(self.workbook, std::ptr::null(), 0) };
    }

    /// The page draws the window's title bar, in place of Windows'. Until it says so ([`Self::title_bar`]) the window shows an
    /// empty one in the colors of `look`. Call it before the window shows.
    pub fn draw_title_bar(&self, look: &StartLook) -> Result<(), String> {
        let bar = TitleBar::over(self.root, look.bar, look.bar_ink)?;
        let _ = self.slot.bar.set(bar);
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe { SetWindowPos(self.root, std::ptr::null_mut(), 0, 0, 0, 0, flags) };
        // Its inside has grown, though the window has not.
        size_chain_child(self.root);
        if let Some(bar) = self.slot.bar.get() {
            bar.place();
        }
        Ok(())
    }

    /// What the page says of its title bar: `here GROUND INK`, `drag`, `size`, `menu` or `menu X Y`. Whether it was
    /// understood.
    pub fn title_bar(&self, message: &str) -> bool {
        self.slot.bar.get().is_some_and(|bar| bar.hear(message))
    }

    /// The page is gone, and its title bar with it.
    pub fn title_bar_stands_in(&self) {
        if let Some(bar) = self.slot.bar.get() {
            bar.stand_in();
        }
    }

    /// Whether the title bar shows that the person works in this window. `None` where Windows draws it.
    pub fn title_bar_active(&self) -> Option<bool> {
        self.slot.bar.get().map(|bar| bar.is_active())
    }

    /// Sets the outermost window's title.
    pub fn set_title(&self, title: &str) {
        set_window_title(self.root as usize, title);
    }

    /// The outermost window's place, when it has one.
    pub fn placement(&self) -> Option<Placement> {
        placement_of(self.root as usize)
    }

    /// Puts the window where `place` says and shows it (without taking the focus unless it is
    /// maximized).
    pub fn show_placement(&self, place: &Placement) {
        let mut placement: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
        placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        placement.rcNormalPosition = RECT {
            left: place.left,
            top: place.top,
            right: place.right,
            bottom: place.bottom,
        };
        placement.showCmd = if place.maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOWNOACTIVATE
        } as u32;
        unsafe {
            SetWindowPlacement(self.root, &placement);
            UpdateWindow(self.workbook);
        }
    }

    /// Runs the thread's pending messages for `duration`.
    pub fn pump_for(&self, duration: Duration) {
        let start = Instant::now();
        loop {
            pump_pending();
            if start.elapsed() >= duration {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The innermost window (EXCEL7), where an application puts its page.
    pub fn workbook_hwnd(&self) -> HWND {
        self.workbook
    }

    /// Sizes the window chain to `width` by `height` client pixels and shows it without taking
    /// the focus.
    pub fn show(&self, width: i32, height: i32) {
        self.size(width, height);
        unsafe {
            ShowWindow(self.root, SW_SHOWNOACTIVATE);
            // Painted at once: the program has much to do before it reads its messages.
            UpdateWindow(self.workbook);
        }
    }

    /// Puts this window a little below and beside `other`, as the next window of a program goes: at the top left of the
    /// screen again where little of it would show.
    pub fn step_from(&self, other: usize) {
        let mut place: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            if GetWindowRect(other as HWND, &mut place) != 0 {
                let step = 26 * GetDpiForWindow(self.root) as i32 / 96;
                let (mut left, mut top) = (place.left + step, place.top + step);
                let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
                if GetMonitorInfoW(MonitorFromWindow(other as HWND, MONITOR_DEFAULTTONEAREST), &mut screen) != 0 {
                    let room = screen.rcWork;
                    if left + 10 * step > room.right || top + 10 * step > room.bottom {
                        (left, top) = (room.left, room.top);
                    }
                }
                let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(self.root, std::ptr::null_mut(), left, top, 0, 0, flags);
            }
        }
    }

    /// Sizes the window chain to `width` by `height` client pixels and leaves it hidden: a page
    /// can load in it before anyone shows it ([`show_window`]), as a COM-started program's does.
    pub fn size(&self, width: i32, height: i32) {
        unsafe {
            let mut frame = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            AdjustWindowRectExForDpi(&mut frame, ROOT_STYLE, 0, 0, GetDpiForWindow(self.root));
            if self.slot.bar.get().is_some() {
                frame.top = 0;
            }
            SetWindowPos(
                self.root,
                std::ptr::null_mut(),
                0,
                0,
                frame.right - frame.left,
                frame.bottom - frame.top,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// The outermost window (XLMAIN), as the number add-ins read from `Application.Hwnd`.
    pub fn hwnd(&self) -> usize {
        self.root as usize
    }

    /// The client size of the innermost window, when it has one.
    pub fn client_size(&self) -> Option<(i32, i32)> {
        client_size(self.workbook)
    }

    /// Runs the thread's messages until `path` exists, for at most two minutes.
    pub fn wait_for(&self, path: &Path) -> Result<(), String> {
        let start = Instant::now();
        while !path.exists() {
            pump_pending();
            if start.elapsed() > Duration::from_secs(120) {
                return Err(format!("timed out waiting for {}", path.display()));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}

/// The width and height of the inside of the window `hwnd` in its own pixels, and how many of them a CSS pixel has.
pub fn window_inside(hwnd: usize) -> Option<(i32, i32, f64)> {
    let (width, height) = client_size(hwnd as HWND)?;
    let dots = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd as HWND) };
    (dots != 0).then(|| (width, height, f64::from(dots) / 96.))
}

/// How wide the screen is that has most of the window `hwnd`, in pixels, and how many of them a CSS pixel has.
pub fn screen_width(hwnd: usize) -> Option<(i32, f64)> {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    let (.., scale) = window_inside(hwnd)?;
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let known = unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd as HWND, MONITOR_DEFAULTTONEAREST), &mut info) };
    (known != 0).then(|| (info.rcMonitor.right - info.rcMonitor.left, scale))
}

/// Sets the title of the window `hwnd` (a handle as [`Shell::hwnd`] gives it), from a closure that
/// cannot hold the shell.
pub fn set_window_title(hwnd: usize, title: &str) {
    unsafe { SetWindowTextW(hwnd as HWND, wide(title).as_ptr()) };
}

/// Whether the window `hwnd` (a handle as [`Shell::hwnd`] gives it) shows.
pub fn window_visible(hwnd: usize) -> bool {
    unsafe { IsWindowVisible(hwnd as HWND) != 0 }
}

/// Whether the window takes the mouse and the keyboard: not while a dialog of another window is open. Gives whether it
/// did before.
pub fn enable_window(hwnd: usize, enabled: bool) -> bool {
    unsafe { EnableWindow(hwnd as HWND, i32::from(enabled)) == 0 }
}

/// Whether the person works in the window `hwnd`: it is the one in the foreground.
pub fn window_active(hwnd: usize) -> bool {
    unsafe { GetForegroundWindow() == hwnd as HWND }
}

/// The Esc key, while a window of this program is in the foreground: whether it is down, and whether it was pressed since
/// the last question. This takes no window message, so a running calculation can ask.
pub fn escape_key() -> (bool, bool) {
    let mut process = 0;
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        let key = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(i32::from(VK_ESCAPE)) as u16;
        if process != windows_sys::Win32::System::Threading::GetCurrentProcessId() {
            return (false, false);
        }
        (key & 0x8000 != 0, key & 1 != 0)
    }
}

/// Shows (and brings forward) or hides the window `hwnd`, from a closure that cannot hold the shell.
pub fn show_window(hwnd: usize, visible: bool) {
    unsafe {
        ShowWindow(hwnd as HWND, if visible { SW_SHOW } else { SW_HIDE });
        if visible {
            SetForegroundWindow(hwnd as HWND);
        }
    }
}

/// The place of the window `hwnd`, when it has one.
pub fn placement_of(hwnd: usize) -> Option<Placement> {
    let mut placement: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
    placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
    (unsafe { GetWindowPlacement(hwnd as HWND, &mut placement) } != 0).then(|| Placement {
        left: placement.rcNormalPosition.left,
        top: placement.rcNormalPosition.top,
        right: placement.rcNormalPosition.right,
        bottom: placement.rcNormalPosition.bottom,
        maximized: placement.showCmd == SW_SHOWMAXIMIZED as u32,
    })
}

/// The client size of `window` in pixels, when it has one.
pub fn client_size(window: HWND) -> Option<(i32, i32)> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    (unsafe { GetClientRect(window, &mut rect) } != 0)
        .then(|| (rect.right - rect.left, rect.bottom - rect.top))
}

/// Dispatches every message waiting for this thread. What is for its own message loop, the program's end and a finished
/// [`crate::Background`] job, that loop gets afterwards.
pub fn pump_pending() {
    let mut message: MSG = unsafe { std::mem::zeroed() };
    let (mut quits, mut finished) = (None, false);
    while unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
        if message.message == WM_QUIT {
            quits = Some(message.wParam as i32);
            continue;
        }
        if message.hwnd.is_null() && message.message == crate::WM_BACKGROUND {
            finished = true;
            continue;
        }
        if crate::task_pane::takes(&message) {
            continue;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    unsafe {
        if finished {
            PostThreadMessageW(windows_sys::Win32::System::Threading::GetCurrentThreadId(), crate::WM_BACKGROUND, 0, 0);
        }
        if let Some(code) = quits {
            PostQuitMessage(code);
        }
    }
}

/// Dispatches every window message waiting for this thread, while code below the message loop
/// is paused (VBA stopped in the debugger): a message posted to the thread itself (a timer's
/// tick, a finished [`crate::Background`] job) is not for that code and stays for the thread's
/// own loop, which gets it again once the pause ends. A tick is not kept: its timer raises the
/// next. Whether Escape was pressed in one of the windows meanwhile.
pub fn pump_window_messages() -> bool {
    let mut message: MSG = unsafe { std::mem::zeroed() };
    let mut held = Vec::new();
    let mut escaped = false;
    while unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
        if message.hwnd.is_null() {
            if message.message != WM_TIMER {
                held.push(message);
            }
            continue;
        }
        escaped |= message.message == WM_KEYDOWN && message.wParam == usize::from(VK_ESCAPE);
        if crate::task_pane::takes(&message) {
            continue;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let thread = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    for message in held {
        if message.message == WM_QUIT {
            unsafe { PostQuitMessage(message.wParam as i32) };
        } else {
            unsafe { PostThreadMessageW(thread, message.message, message.wParam, message.lParam) };
        }
    }
    escaped
}

impl Drop for Shell {
    fn drop(&mut self) {
        // Detach the handler before anything it reaches is released. A later WM_GETOBJECT
        // must never find it, including while COM releases pump sent messages.
        self.set_object_handler(None);
        self.set_close_handler(None);
        unsafe {
            SetWindowLongPtrW(self.workbook, GWLP_USERDATA, 0);
            SetWindowLongPtrW(self.root, GWLP_USERDATA, 0);
        }
        if let Some(bar) = self.slot.bar.get() {
            bar.forget();
        }
        unsafe {
            DestroyWindow(self.root);
            CoUninitialize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: a Win32 parent chain must be visible and sized before WebView2 starts.
    #[test]
    fn shown_shell_exposes_and_sizes_the_webview_parent() {
        let shell = Shell::new("Desktop shell paint test").unwrap();
        let root = shell.hwnd() as HWND;
        let workbook = shell.workbook_hwnd();
        assert_eq!(unsafe { IsWindowVisible(workbook) }, 0);

        shell.show(800, 600);
        assert_ne!(unsafe { IsWindowVisible(workbook) }, 0);
        assert_eq!(shell.client_size(), client_size(root));

        let place = shell.placement().unwrap();
        shell.show_placement(&Placement {
            right: place.right + 80,
            bottom: place.bottom + 60,
            ..place
        });
        assert_ne!(unsafe { IsWindowVisible(workbook) }, 0);
        assert_eq!(shell.client_size(), client_size(root));
    }

    /// Native-only: the window has its picture as soon as it is shown, before the program reads a message, and again
    /// after it changed its size.
    #[test]
    fn a_shown_shell_has_its_start_picture_at_once() {
        let shell = Shell::new("Desktop start picture test").unwrap();
        let look = StartLook {
            ground: [20, 40, 60],
            ink: [250, 240, 230],
            accent: [0, 0, 0],
            ..StartLook::first("DNA Calc", false)
        };
        shell.start_with(look);
        shell.show(800, 600);
        let seen = || unsafe {
            let window = shell.workbook_hwnd();
            let (width, height) = client_size(window).unwrap();
            let dc = GetDC(window);
            // The ground in a corner far out, and the ink within the name.
            let corner = GetPixel(dc, width - 2, height - 2);
            let (left, top) = (width / 2 - 100, height / 2 + place::NAME_TOP);
            let ink = (0..200 * place::NAME_LINE)
                .any(|at| GetPixel(dc, left + at % 200, top + at / 200) & 0xFF > 200);
            // The bar, near its two ends.
            let bar = [10, place::BAR_WIDTH - 10]
                .map(|at| GetPixel(dc, (width - place::BAR_WIDTH) / 2 + at, height / 2 + place::BAR_TOP + 1));
            ReleaseDC(window, dc);
            (corner, ink, bar)
        };
        let whole = (0x3C_28_14, true, [0x00_00_00, 0x55_46_36]);
        assert_eq!(seen(), whole);
        shell.size(900, 700);
        shell.pump_for(Duration::from_millis(50));
        assert_eq!(seen(), whole);
    }

    /// Native-only: a COM-started program sizes its window chain hidden, and shows it when a
    /// client sets `Application.Visible` (dc-4ov5z).
    #[test]
    fn a_sized_hidden_shell_shows_when_asked() {
        let shell = Shell::new("Desktop shell hidden test").unwrap();
        shell.size(800, 600);
        assert!(!window_visible(shell.hwnd()));
        let (width, height) = shell.client_size().unwrap();
        assert!(width > 600 && height > 400, "{width}x{height}");
        show_window(shell.hwnd(), true);
        assert!(window_visible(shell.hwnd()));
        assert_ne!(unsafe { IsWindowVisible(shell.workbook_hwnd()) }, 0);
        show_window(shell.hwnd(), false);
        assert!(!window_visible(shell.hwnd()));
    }
}
